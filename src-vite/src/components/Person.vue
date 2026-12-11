<template>
  <div class="sidebar-panel relative overflow-hidden">
    <!-- Face Indexing Progress Overlay -->
    <div v-if="isIndexing" 
      class="absolute inset-0 z-50 bg-base-200/80 backdrop-blur-md"
    >
      <div class="mt-8 px-2 flex flex-col items-center text-base-content/30">
        <IconUpdate class="w-8 h-8 mb-2 animate-spin" />
        <span class="text-sm text-center">
          {{ indexProgress.phase === 'clustering' 
            ? $t('face_index.clustering') 
            : $t('face_index.indexing', { current: indexProgress.current.toLocaleString(), total: indexProgress.total.toLocaleString() }) 
          }}
        </span>
        <span v-if="indexProgress.phase === 'clustering' && clusterProgressText" class="text-xs text-center mt-1">
          {{ clusterProgressText }}
        </span>
        <span v-else-if="indexProgress.faces_found > 0" class="text-xs text-center mt-1">
          {{ $t('face_index.faces_found', { count: indexProgress.faces_found.toLocaleString() }) }}
        </span>
        <button class="btn btn-primary btn-sm mt-4" @click="clickCancelIndex">
          <IconClose class="w-4 h-4" />
          {{ $t('face_index.cancel') }}
        </button>
      </div>
    </div>

    <!-- Incomplete Indexing Warning Banner -->
    <div v-if="allPersons.length > 0 && incompleteCount > 0 && !isIndexing" class="flex-none px-2 py-2">
        <div class="p-3 rounded-box flex flex-row items-center gap-2">
          <IconUpdate class="w-5 h-5 shrink-0" />
          <span class="text-xs flex-1">
            {{ $t('face_index.incomplete', { count: incompleteCount.toLocaleString() }) }}
          </span>
          <button class="btn btn-xs btn-primary" @click="clickIndexFaces">
            {{ $t('face_index.resume') }}
          </button>
        </div>
    </div>

    <div class="sidebar-panel-header">
      <span class="sidebar-panel-header-title flex-1 min-w-0 overflow-hidden text-ellipsis whitespace-nowrap">
        {{ titlebar }}<template v-if="allPersonCount > 0"> ({{ allPersonCount.toLocaleString() }})</template>
      </span>
      <span class="px-1.5 h-5 inline-flex items-center rounded-box text-xs font-semibold tracking-[0.08em] text-warning border border-warning/30 bg-warning/10 cursor-default">
        BETA
      </span>

      <SortMenuButton v-model="config.settings.personSort" kind="category" />
      <ContextMenu :menuItems="personPanelMenuItems" :iconMenu="IconMore" :smallIcon="true" />
    </div>

    <div class="mx-1 mb-2 px-1 shrink-0">
      <select v-model="personFilter" class="select select-sm w-full mb-2" :disabled="isIndexing || peopleSaving"
        :aria-label="$t('people_control.filter')">
        <option value="all">{{ $t('people_control.all') }}</option>
        <option value="named">{{ $t('people_control.named') }}</option>
        <option value="unknown">{{ $t('people_control.unknown') }}</option>
        <option value="needs_review">{{ $t('people_control.needs_review') }}</option>
        <option value="ignored">{{ $t('people_control.ignored') }}</option>
      </select>
      <div
        :class="[
          'h-8 flex items-center rounded-box transition-colors bg-base-100/40',
          isPersonSearchFocused ? 'border-2 border-primary' : 'border border-base-content/10 hover:border-base-content/30',
          personSearchDisabled ? 'opacity-50' : '',
        ]"
      >
        <IconSearch class="ml-2 w-4 h-4 shrink-0" :class="isPersonSearchFocused ? 'text-primary/70' : 'text-base-content/30'" />
        <input
          v-model="personSearch"
          type="text"
          :disabled="personSearchDisabled"
          :placeholder="$t('menu.person.search')"
          class="w-full min-w-0 bg-transparent border-none focus:ring-0 px-2 text-sm placeholder-base-content/30 focus:outline-none disabled:opacity-50"
          @focus="isPersonSearchFocused = true"
          @blur="isPersonSearchFocused = false"
        />
        <button
          v-if="personSearch"
          type="button"
          :disabled="personSearchDisabled"
          class="cursor-pointer disabled:cursor-default mr-1 p-1 rounded-box text-base-content/30 hover:text-base-content/70 disabled:opacity-30"
          @click="personSearch = ''"
        >
          <IconClose class="w-4 h-4" />
        </button>
      </div>
      <button v-if="personFilter === 'needs_review' && allPersons.length" class="t-button-default w-full mt-2"
        :disabled="isIndexing || isLoadingPersons || peopleSaving" @click="startReview">{{ $t('face_review.review_faces') }}</button>
    </div>

    <!-- Person List -->
    <div
      v-if="allPersons.length > 0"
      class="grow overflow-x-hidden overflow-y-auto"
      @scroll="handlePersonListScroll"
    >
      <ul>
        <li v-for="person in sortedPersons" :key="person.id" :id="'person-' + person.id">
          <div
            :class="[
              'sidebar-item gap-2 group',
              selectedPerson && selectedPerson.id === person.id && !isRenamingPerson ? 'sidebar-item-selected' : 'sidebar-item-hover',
            ]"
            @click="selectPerson(person)"
            @contextmenu.prevent.stop="(e: MouseEvent) => handlePersonContextMenu(person, e)"
          >
            <!-- Face thumbnail -->
            <div class="w-8 h-8 rounded-full overflow-hidden bg-base-300/70 ring-1 ring-base-content/5 shrink-0 flex items-center justify-center">
              <img 
                v-if="person.thumbnail" 
                :src="'data:image/jpeg;base64,' + person.thumbnail" 
                class="w-full h-full object-cover"
              />
              <IconPerson v-else class="w-5 h-5 text-base-content/30" />
            </div>
            
            <!-- Name input or display -->
            <input v-if="selectedPerson && selectedPerson.id === person.id && isRenamingPerson"
              ref="personInputRef"
              type="text"
              maxlength="255"
              class="input px-1 flex-1 focus:border text-base"
              v-model="person.name"
              @keydown.enter.stop.prevent="handleRenamePerson"
              @keydown.esc.stop.prevent="cancelRenamePerson"
              @blur="handleRenamePerson"
            />
            <template v-else>
              <span class="sidebar-item-label">
                {{ getPersonDisplayName(person) }}
              </span>
              <div class="ml-auto flex flex-row items-center text-base-content/30">
                <span v-if="!person.is_ignored && person.unconfirmed_count" class="text-xs text-primary shrink-0 mr-2"
                  :title="$t('people_control.unconfirmed_faces', { count: person.unconfirmed_count })">
                  {{ $t('people_control.to_review', { count: person.unconfirmed_count.toLocaleString() }) }}
                </span>
                <span v-if="person.count" class="sidebar-item-count shrink-0" :title="$t('people_control.photo_count', { count: person.count })">
                  {{ person.count.toLocaleString() }}
                </span>
                <div :class="[
                    selectedPerson?.id === person.id ? '' : 'hidden group-hover:flex'
                  ]"
                >
                  <ContextMenu
                    :ref="(el: any) => { if (el) personContextMenus[person.id] = el }"
                    :iconMenu="IconMore"
                    :menuItems="getMoreMenuItems()"
                    :smallIcon="true"
                  />
                </div>
              </div>
            </template>
          </div>
        </li>
      </ul>
    </div>

    <div v-else-if="isLoadingPersons" class="mt-2 px-2 flex flex-col items-center justify-center text-base-content/30">
      <span class="text-sm text-center">{{ $t('tooltip.loading') }}</span>
    </div>

    <div v-else-if="personSearch" class="sidebar-empty text-sm">
      <span class="text-center">{{ $t('tooltip.not_found.person') }}</span>
    </div>

    <div v-else-if="!isIndexing && personFilter === 'needs_review'" class="sidebar-empty text-sm">
      <span class="text-center">{{ $t('people_control.none_needing_review') }}</span>
    </div>

    <!-- No Persons Found Message -->
    <div v-else-if="!isIndexing && incompleteCount > 0 && personFilter === 'all'" class="mt-2 px-2 flex flex-col items-center justify-center text-base-content/30">
      <span class="text-sm text-center">{{ $t('face_index.incomplete', { count: incompleteCount.toLocaleString() }) }}</span>
      <button class="btn btn-primary btn-sm mt-4 rounded-box" @click="clickIndexFaces">
        <IconUpdate class="w-4 h-4" />
        {{ $t('face_index.resume') }}
      </button>
    </div>

    <div v-else-if="!isIndexing" class="mt-2 px-2 flex flex-col items-center justify-center text-base-content/30">
      <span class="text-sm text-center">{{ $t('tooltip.not_found.person') }}</span>
    </div>

  </div>

  <AssignPersonDialog v-if="assignPerson" :source="assignPerson" :libraryId="assignPerson._libraryId" :indexing="isIndexing"
    @close="assignPerson = null" @assigned="groupAssigned" />
  <FaceReviewDialog v-if="faceReview" :person="faceReview.person" :notFaces="faceReview.notFaces"
    :peopleView="{ sort: config.settings.personSort, filter: personFilter, search: personSearch.trim() }"
    :indexing="isIndexing" @person-changed="selectReviewPerson"
    @close="faceReview = null" @changed="refreshReviewPeople" />
  <MessageBox v-if="undoMerge && lastMerge" :title="$t('face_review.undo_title')"
    :message="$t('face_review.undo_message', { source: lastMerge.source_name, target: lastMerge.target_name }) + (lastMerge.blocked_reason ? '\n\n' + lastMerge.blocked_reason : '')"
    :OkText="$t('face_review.undo')" :cancelText="$t('msgbox.cancel')" :focusCancel="true"
    :isLoading="undoSaving" :okDisabled="!lastMerge.can_undo" @ok="confirmUndoMerge" @cancel="undoMerge = false" />

  <MessageBox v-if="ignorePerson" :title="$t('people_control.ignore')"
    :message="$t('people_control.ignore_message', { person: getPersonDisplayName(ignorePerson) })"
    :OkText="$t('people_control.ignore')" :cancelText="$t('msgbox.cancel')" :isLoading="peopleSaving"
    @ok="changeIgnored(ignorePerson, true)" @cancel="ignorePerson = null" />

  <MessageBox
    v-if="renameState.pending"
    :title="$t('msgbox.merge_person.title')"
    :message="$t('msgbox.merge_person.content', { person: renameState.pending.name })"
    :OkText="$t('msgbox.merge_person.ok')"
    :thirdText="$t('msgbox.merge_person.keep_separate')"
    :cancelText="$t('msgbox.cancel')"
    :isLoading="renameState.busy"
    :focusCancel="true"
    @ok="personRename.confirm(true)"
    @third="personRename.confirm(false)"
    @cancel="personRename.cancel"
  >
    <div class="mt-3 max-h-64 overflow-y-auto space-y-2">
      <label v-for="match in renameState.pending.matches" :key="match.id"
        class="flex items-center gap-3 p-2 rounded-box bg-base-200 cursor-pointer">
        <input v-if="renameState.pending.matches.length > 1" v-model="renameState.targetId"
          type="radio" name="merge-person-target" :value="match.id" :disabled="renameState.busy" class="radio radio-sm" />
        <img v-if="match.thumbnail" :src="'data:image/jpeg;base64,' + match.thumbnail"
          alt="" class="w-10 h-10 rounded-full object-cover" />
        <IconPerson v-else class="w-10 h-10 text-base-content/30" />
        <div>
          <div class="text-sm font-semibold">{{ match.name }}</div>
          <div class="text-xs text-base-content/60">{{ $t('msgbox.merge_person.photos', { count: match.count || 0 }) }}</div>
        </div>
      </label>
    </div>
    <p class="mt-3 text-xs text-base-content/60">{{ $t('msgbox.merge_person.explanation') }}</p>
  </MessageBox>

  <!-- Reset faces confirmation -->
  <MessageBox
    v-if="showResetFacesMsgbox"
    :title="$t('msgbox.reset_faces.title')"
    :message="$t('msgbox.reset_faces.content')"
    :OkText="$t('msgbox.reset_faces.ok')"
    :cancelText="$t('msgbox.cancel')"
    :warningOk="true"
    @ok="onResetFacesConfirm"
    @cancel="showResetFacesMsgbox = false"
  />

  <teleport to="body">
    <transition name="fade">
      <div
        v-if="isBetaTooltipVisible && config.settings.showToolTip"
        ref="betaTooltipRef"
        class="fixed z-1000 px-2 py-1 text-xs whitespace-nowrap rounded-box bg-neutral text-neutral-content shadow-lg pointer-events-none"
        :style="betaTooltipStyle"
      >
        {{ $t('tooltip.beta.person') }}
      </div>
    </transition>
  </teleport>
</template>

<script setup lang="ts">
import { ref, reactive, onMounted, onUnmounted, computed, nextTick, watch } from 'vue';
import { listen } from '@tauri-apps/api/event';
import FaceReviewDialog from '@/components/FaceReviewDialog.vue';
import AssignPersonDialog from '@/components/AssignPersonDialog.vue';
import { useI18n } from 'vue-i18n';
import { config, libConfig } from '@/common/config';
import { getPersonsPage, renamePerson, mergePersons, getLatestPersonMerge, undoPersonMerge, setPersonIgnored, indexFaces, cancelFaceIndex, isFaceIndexing, listenFaceIndexProgress, listenFaceIndexFinished, listenClusterProgress, resetFaces, getFaceStats } from '@/common/api';
import { createPersonRename, type PersonRenameState } from '@/common/personRename';
import { useLibraryChangeRefresh } from '@/composables/useLibraryChangeRefresh';
import { useToast } from '@/common/toast';
import { SIDEBAR, PERSON_PAGE_SIZE } from '@/common/constants';
import { 
  IconPerson, 
  IconMore, 
  IconRename, 
  IconTrash,
  IconUpdate,
  IconClose,
  IconSearch,
} from '@/common/icons';

import ContextMenu from '@/components/ContextMenu.vue';
import MessageBox from '@/components/MessageBox.vue';
import SortMenuButton from '@/components/SortMenuButton.vue';

const props = defineProps({
  titlebar: {
    type: String,
    required: true
  }
});

const emit = defineEmits(['editDataChanged']);
const toast = useToast();

/// i18n
const { locale, messages } = useI18n();
const localeMsg = computed(() => messages.value[locale.value] as any);

// persons
const allPersons = ref<any[]>([]);
const selectedPerson = ref<any>(null);
const isRenamingPerson = ref(false);
const originalPersonName = ref('');
const faceReview = ref<{ person?: any; notFaces?: boolean } | null>(null);
const assignPerson = ref<any>(null);
const ignorePerson = ref<any>(null);
const peopleSaving = ref(false);
const personFilter = computed({
  get: () => config.settings.personFilter || 'all',
  set: value => { config.settings.personFilter = value; },
});
const lastMerge = ref<any>(null);
const undoMerge = ref(false);
const undoSaving = ref(false);
const personInputRef = ref<HTMLInputElement[]>([]);
const isIndexing = ref(false);
const indexProgress = ref({
  current: 0,
  total: 0,
  faces_found: 0,
  phase: 'indexing'
});
const clusterProgress = ref({
  phase: '',
  current: 0,
  total: 0
});
const incompleteCount = ref(0);
const personContextMenus = ref<Record<number, any>>({});
const isLoadingPersons = ref(true);
const isLoadingMorePersons = ref(false);
const hasMorePersons = ref(false);
const allPersonCount = ref(0);
const personSearch = ref('');
const isPersonSearchFocused = ref(false);
// Disable search only for a truly empty library; never lock it on a zero-match
// search (allPersonCount now reflects the query), so the user can always clear it.
const personSearchDisabled = computed(
  () => !isLoadingPersons.value && allPersonCount.value === 0 && !personSearch.value,
);

let personLoadRequest = 0;
let mergeHistoryRequest = 0;
let personSearchTimer: ReturnType<typeof setTimeout> | null = null;
let isPersonMounted = true;
const renameState = reactive<PersonRenameState>({ busy: false, pending: null, targetId: null });
const personRename = createPersonRename(renameState, {
  libraryId: () => libConfig._libraryId,
  rename: renamePerson,
  merge: mergePersons,
  error: message => toast.error(message),
  saved: async person => {
    if (!isPersonMounted) return;
    selectPerson(person);
    await loadPersons(true, true);
    emit('editDataChanged');
  },
});

function handlePersonContextMenu(person: any, event: MouseEvent) {
  selectPerson(person);
  personContextMenus.value[person.id]?.open?.(event.clientX, event.clientY);
}
const betaBadgeRef = ref<HTMLElement | null>(null);
const betaTooltipRef = ref<HTMLElement | null>(null);
const isBetaTooltipVisible = ref(false);
const betaTooltipStyle = ref<Record<string, string>>({});

// Event listener unsubscribe functions
let unlistenProgress: (() => void) | null = null;
let unlistenFinished: (() => void) | null = null;
let unlistenCluster: (() => void) | null = null;
let unlistenFacesChanged: (() => void) | null = null;

const sortedPersons = computed(() => allPersons.value);

// Computed property to format cluster progress text using i18n
const { t } = useI18n();
const getPersonDisplayName = (person: any) => person?.name || t('menu.person.unnamed');
const clusterProgressText = computed(() => {
  const { phase, current, total } = clusterProgress.value;
  switch (phase) {
    case 'graph':
      return t('face_index.cluster_graph', { percent: current });
    case 'iterate':
      return t('face_index.cluster_iterate', { current, total });
    case 'converged':
      return t('face_index.cluster_converged', { current });
    case 'assign':
      return t('face_index.cluster_assign', { current, total });
    case 'thumbnail':
      return t('face_index.cluster_thumbnail', { current, total });
    default:
      return '';
  }
});

const personPanelMenuItems = computed(() => [
  { label: t('people_control.review_not_faces'), icon: IconPerson, disabled: isIndexing.value || peopleSaving.value,
    action: () => { faceReview.value = { notFaces: true }; } },
  { label: t('face_review.undo_merge'), icon: IconUpdate, disabled: !lastMerge.value || isIndexing.value || undoSaving.value,
    action: () => { undoMerge.value = true; } },
  { label: '-', action: null },
  {
    label: localeMsg.value.menu.person.index_faces,
    icon: IconUpdate,
    action: () => clickIndexFaces(),
    disabled: isIndexing.value,
  },
  { label: "-", action: null },
  {
    label: localeMsg.value.menu.person.reset_index,
    icon: IconTrash,
    action: () => clickResetFaces(),
    disabled: isIndexing.value,
  },
]);

// message boxes
const showResetFacesMsgbox = ref(false);

// more menuitems
const getMoreMenuItems = () => [
  {
    label: t('face_review.review_faces'), icon: IconPerson, disabled: isIndexing.value || renameState.busy,
    action: () => { if (selectedPerson.value) faceReview.value = { person: { ...selectedPerson.value } }; },
  },
  {
    label: t('person_assignment.menu'), icon: IconPerson,
    disabled: isIndexing.value || peopleSaving.value || renameState.busy || !!renameState.pending || selectedPerson.value?.is_ignored,
    action: () => {
      if (!selectedPerson.value || selectedPerson.value.is_ignored || isIndexing.value) return;
      cancelRenamePerson();
      assignPerson.value = { ...selectedPerson.value, _libraryId: libConfig._libraryId };
    },
  },
  { label: '-', action: null },
  {
    label: localeMsg.value.menu?.person?.rename || 'Rename',
    icon: IconRename,
    disabled: renameState.busy || !!renameState.pending || isIndexing.value || selectedPerson.value?.is_ignored,
    action: () => {
      isRenamingPerson.value = true;
      originalPersonName.value = selectedPerson.value?.name || '';
      nextTick(() => {
        if (personInputRef.value && personInputRef.value[0]) {
          personInputRef.value[0].focus();
        }
      });
    }
  },
  { label: "-", action: null },
  {
    label: selectedPerson.value?.is_ignored ? t('people_control.restore') : t('people_control.ignore'),
    icon: IconTrash,
    disabled: isIndexing.value || peopleSaving.value || renameState.busy,
    action: () => {
      if (!selectedPerson.value) return;
      if (selectedPerson.value.is_ignored) void changeIgnored({ ...selectedPerson.value }, false);
      else ignorePerson.value = { ...selectedPerson.value };
    },
  },
];

function startReview() {
  if (isIndexing.value || isLoadingPersons.value || peopleSaving.value) return;
  const target = allPersons.value.find(row => row.id === selectedPerson.value?.id) || allPersons.value[0];
  if (target) { selectPerson(target); faceReview.value = { person: { ...target } }; }
}

onMounted(async () => {
  const stopFaces = await listen<any>('faces-changed', event => {
    if (event.payload?.library_id === libConfig._libraryId) { void refreshReviewPeople(); void loadLastMerge(); }
  });
  if (isPersonMounted) unlistenFacesChanged = stopFaces; else stopFaces();
  void loadLastMerge();
  loadPersons();
  checkFaceStats();
  
  // Check if indexing is already running and restore progress
  const [isRunning, progress] = await isFaceIndexing();
  
  if (isRunning) {
    isIndexing.value = true;
    if (progress) {
      indexProgress.value = progress;
    }
  }
  
  // Set up event listeners for face indexing progress
  unlistenProgress = await listenFaceIndexProgress((event: any) => {
    isIndexing.value = true; // Show overlay when receiving progress events
    indexProgress.value = event.payload;
  });
  
  unlistenFinished = await listenFaceIndexFinished((event: any) => {
    isIndexing.value = false;
    indexProgress.value = { current: 0, total: 0, faces_found: 0, phase: 'indexing' };
    clusterProgress.value = { phase: '', current: 0, total: 0 };
    if (event.payload?.error) {
      toast.error(String(event.payload.error));
    }
    loadPersons(); // Reload persons after indexing completes
    checkFaceStats();
  });
  
  // Listen for detailed clustering progress
  unlistenCluster = await listenClusterProgress((event: any) => {
    clusterProgress.value = event.payload;
  });
});

watch(() => config.settings.personSort, () => {
  loadPersons();
});
watch(personFilter, () => { cancelRenamePerson(); void loadPersons(true, true); });
watch(() => libConfig._libraryId, () => {
  assignPerson.value = null;
  ignorePerson.value = null; faceReview.value = null;
  personRename.invalidate(); selectedPerson.value = null;
  void loadPersons(true, true); void loadLastMerge(); void checkFaceStats();
});

watch(personSearch, () => {
  if (personSearchTimer) clearTimeout(personSearchTimer);
  personLoadRequest++;
  allPersons.value = [];
  hasMorePersons.value = false;
  isLoadingPersons.value = true;
  isLoadingMorePersons.value = false;
  personSearchTimer = setTimeout(() => {
    personSearchTimer = null;
    void loadPersons();
  }, 200);
});

onUnmounted(() => {
  isPersonMounted = false;
  personRename.invalidate();
  personLoadRequest++;
  if (personSearchTimer) clearTimeout(personSearchTimer);
  if (unlistenProgress) unlistenProgress();
  if (unlistenFinished) unlistenFinished();
  if (unlistenCluster) unlistenCluster();
  if (unlistenFacesChanged) unlistenFacesChanged();
});

async function loadPersons(reset = true, validateSelectedPerson = false) {
  if (!reset && (!hasMorePersons.value || isLoadingMorePersons.value || isLoadingPersons.value)) return;

  const requestId = reset ? ++personLoadRequest : personLoadRequest;
  const libraryId = libConfig._libraryId;
  const search = personSearch.value.trim();
  if (reset) {
    isLoadingPersons.value = true;
    allPersons.value = [];
    hasMorePersons.value = false;
  } else {
    isLoadingMorePersons.value = true;
  }

  try {
    const page = await getPersonsPage({
      sort: config.settings.personSort,
      offset: reset ? 0 : allPersons.value.length,
      limit: PERSON_PAGE_SIZE,
      search,
      filter: personFilter.value,
      refreshSummary: validateSelectedPerson
        ? { selectedPersonId: libConfig.person?.id ?? null }
        : null,
    });
    if (!isPersonMounted || requestId !== personLoadRequest || libraryId !== libConfig._libraryId) return;

    if (page) {
      const selectedPersonWasFiltered = validateSelectedPerson && page.selected_person_visible === false;
      if (selectedPersonWasFiltered) {
        selectedPerson.value = null;
        if (libConfig.person) {
          libConfig.person.id = null;
          libConfig.person.name = null;
        }
      }
      const people = page.persons.map(person => ({ ...person, _libraryId: libraryId }));
      allPersons.value = reset ? people : [...allPersons.value, ...people];
      if (selectedPerson.value && !isRenamingPerson.value) {
        selectedPerson.value = allPersons.value.find(person => person.id === selectedPerson.value.id) || selectedPerson.value;
      }
      hasMorePersons.value = page.has_more;
      // `total` is the search-filtered visible count, so the header reflects the query.
      allPersonCount.value = page.total;
      if (allPersons.value.length > 0 && !selectedPerson.value && !selectedPersonWasFiltered) {
        const index = allPersons.value.findIndex(p => p.id === libConfig.person?.id);
        selectPerson(allPersons.value[index >= 0 ? index : 0]);
      }
    } else if (libConfig.person) {
      libConfig.person.id = null;
    }
  } finally {
    if (requestId === personLoadRequest) {
      isLoadingPersons.value = false;
      isLoadingMorePersons.value = false;
    }
  }
}

function handlePersonListScroll(event: Event) {
  const target = event.currentTarget as HTMLElement;
  if (target.scrollTop + target.clientHeight < target.scrollHeight - 24) return;
  void loadPersons(false);
}

function selectPerson(person: any) {
  if (isRenamingPerson.value) return;
  selectedPerson.value = person;
  if (!libConfig.person) {
    libConfig.person = { id: null, name: null };
  }
  libConfig.person.id = person.id;
  libConfig.person.name = person.name;
}

let reviewSelectionRequest = 0;
async function selectReviewPerson(person: any, refresh = false) {
  const libraryId = libConfig._libraryId;
  if (!isPersonMounted || person._libraryId !== libraryId || !faceReview.value) return;
  const requestId = ++reviewSelectionRequest;
  const current = () => isPersonMounted && libraryId === libConfig._libraryId && requestId === reviewSelectionRequest
    && !!faceReview.value && selectedPerson.value?.id === person.id;
  selectPerson(person);
  // Expand the sidebar only when navigation reaches beyond its loaded page.
  if (refresh || isLoadingPersons.value || !allPersons.value.some(row => row.id === person.id)) await loadPersons(true, true);
  while (current() && hasMorePersons.value && !allPersons.value.some(row => row.id === person.id)) {
    const previousLength = allPersons.value.length;
    await loadPersons(false);
    if (allPersons.value.length <= previousLength) break;
  }
  if (!current()) return;
  await nextTick();
  if (current()) document.getElementById('person-' + person.id)?.scrollIntoView({ block: 'nearest' });
}

async function refreshReviewPeople() {
  if (faceReview.value?.person && selectedPerson.value) {
    await selectReviewPerson({ ...selectedPerson.value, _libraryId: libConfig._libraryId }, true);
  } else await loadPersons(true, true);
}

async function revealPerson(person: any) {
  if (!isPersonMounted || person._libraryId !== libConfig._libraryId) return false;
  const libraryId = libConfig._libraryId;
  const current = () => isPersonMounted && libraryId === libConfig._libraryId && selectedPerson.value?.id === person.id;
  cancelRenamePerson();
  selectPerson(person);
  // Move out of Unknown/search views that would hide the chosen destination.
  personFilter.value = person.is_named ? 'named' : 'all';
  personSearch.value = '';
  await nextTick();
  if (!current()) return false;
  if (personSearchTimer) clearTimeout(personSearchTimer);
  personSearchTimer = null;
  await loadPersons(true, true);
  while (current() && hasMorePersons.value && !allPersons.value.some(row => row.id === person.id)) {
    const previousLength = allPersons.value.length;
    await loadPersons(false);
    if (allPersons.value.length <= previousLength) break;
  }
  if (!current()) return false;
  await nextTick();
  if (current()) document.getElementById('person-' + person.id)?.scrollIntoView({ block: 'nearest' });
  return current();
}

async function groupAssigned(person: any) {
  if (!isPersonMounted || person._libraryId !== libConfig._libraryId) return;
  assignPerson.value = null;
  if (!await revealPerson(person)) return;
  await loadLastMerge();
  if (!isPersonMounted || person._libraryId !== libConfig._libraryId || selectedPerson.value?.id !== person.id) return;
  emit('editDataChanged');
  toast.success(t('person_assignment.assigned', { person: getPersonDisplayName(person) }));
}

async function handleRenamePerson() {
  if (!isRenamingPerson.value) return;
  const personId = selectedPerson.value?.id;
  const newName = selectedPerson.value?.name?.trim() || '';
  // End editing before awaiting: Enter followed by blur must submit only once.
  cancelRenamePerson();
  if (!newName || personId == null) return;
  await personRename.submit(personId, newName);
}

function cancelRenamePerson() {
  if (!isRenamingPerson.value) return;
  if (selectedPerson.value) {
    selectedPerson.value.name = originalPersonName.value;
  }
  isRenamingPerson.value = false;
}

async function changeIgnored(person: any, ignored: boolean) {
  if (peopleSaving.value || !person) return;
  const libraryId = person._libraryId || libConfig._libraryId;
  if (libraryId !== libConfig._libraryId) { ignorePerson.value = null; return; }
  peopleSaving.value = true;
  try {
    await setPersonIgnored(libraryId, person, ignored);
    if (!isPersonMounted || libraryId !== libConfig._libraryId) return;
    ignorePerson.value = null;
    await loadPersons(true, true);
    emit('editDataChanged');
  } catch (error) {
    if (isPersonMounted && libraryId === libConfig._libraryId) toast.error(String(error));
  } finally { peopleSaving.value = false; }
}

// Called from title bar context menu
async function clickIndexFaces() {
  if (isIndexing.value) {
    return;
  }
  
  isIndexing.value = true;
  try {
    // Get cluster threshold from array using index
    const face = config.settings.face;
    const thresholdIndex = face?.clusterThresholdIndex ?? 2; // Default: Medium (index 2)
    // Use getter for thresholds to ensure we get the latest values, even if state is old
    const thresholds = config.faceClusterThresholds ?? [0.35, 0.45, 0.55, 0.65];
    const clusterEpsilon = thresholds[thresholdIndex] ?? 0.55;
    console.log('clusterEpsilon', clusterEpsilon);
    await indexFaces(clusterEpsilon);
    await loadPersons();
    await checkFaceStats();
  } catch (e) {
    console.error('indexFaces error:', e);
    isIndexing.value = false;
    toast.error(String(e));
  }
}

// Cancel face indexing
async function clickCancelIndex() {
  await cancelFaceIndex();
}

// Reset faces
async function clickResetFaces() {
  showResetFacesMsgbox.value = true;
}

async function onResetFacesConfirm() {
  showResetFacesMsgbox.value = false;
  
  // Reset selection and config
  selectedPerson.value = null;
  if (libConfig.person) {
    libConfig.person.id = null;
    libConfig.person.name = null;
  }

  await resetFaces();
  await loadLastMerge();
  if (personSearch.value) {
    personSearch.value = '';
    await nextTick();
    if (personSearchTimer) clearTimeout(personSearchTimer);
    personSearchTimer = null;
  }
  allPersonCount.value = 0;
  await loadPersons();
  checkFaceStats();
}

async function checkFaceStats() {
  const stats = await getFaceStats();
  if (stats) {
    incompleteCount.value = stats.unprocessed;
  }
}

useLibraryChangeRefresh(() => {
  assignPerson.value = null;
  faceReview.value = null;
  undoMerge.value = false;
  lastMerge.value = null;
  void loadLastMerge();
  cancelRenamePerson();
  personRename.invalidate();
  void loadPersons(true, true);
  void checkFaceStats();
});

// Only refresh the active view. Inactive panel data is refreshed on re-entry.

watch(() => [config.main.sidebarIndex, libConfig.activePane], () => {
  if (libConfig.activePane === 'main' && config.main.sidebarIndex === SIDEBAR.PERSON) {
    void loadPersons(true, true);
    void checkFaceStats();
  }
});

async function showBetaTooltip() {
  if (!config.settings.showToolTip || !betaBadgeRef.value) return;

  isBetaTooltipVisible.value = true;
  await nextTick();

  if (!betaBadgeRef.value || !betaTooltipRef.value) return;

  const rect = betaBadgeRef.value.getBoundingClientRect();
  const tooltipRect = betaTooltipRef.value.getBoundingClientRect();
  const padding = 4;

  let top = rect.bottom + padding;
  let left = rect.left + (rect.width - tooltipRect.width) / 2;

  if (left + tooltipRect.width > window.innerWidth - padding) {
    left = window.innerWidth - tooltipRect.width - padding;
  }
  if (left < padding) {
    left = padding;
  }
  if (top + tooltipRect.height > window.innerHeight - padding) {
    top = rect.top - tooltipRect.height - padding;
  }

  betaTooltipStyle.value = {
    top: `${top}px`,
    left: `${left}px`,
  };
}

function hideBetaTooltip() {
  isBetaTooltipVisible.value = false;
}

async function loadLastMerge() {
  const request = ++mergeHistoryRequest;
  const library = libConfig._libraryId;
  try {
    const result = await getLatestPersonMerge(library);
    if (isPersonMounted && libConfig._libraryId === library && request === mergeHistoryRequest) lastMerge.value = result;
  } catch (error) { console.error('Failed to read person merge history:', error); }
}

async function confirmUndoMerge() {
  if (undoSaving.value || !lastMerge.value?.can_undo) return;
  const library = libConfig._libraryId;
  undoSaving.value = true;
  try {
    const restored = await undoPersonMerge(library, lastMerge.value.id);
    if (!isPersonMounted || library !== libConfig._libraryId) return;
    undoMerge.value = false;
    if (!await revealPerson({ ...restored, _libraryId: library })) return;
    await loadLastMerge();
    if (!isPersonMounted || library !== libConfig._libraryId) return;
    toast.success(t('face_review.merge_undone'));
  } catch (error) { if (library === libConfig._libraryId) { toast.error(String(error)); await loadLastMerge(); } }
  finally { undoSaving.value = false; }
}

defineExpose({
  clickIndexFaces,
  clickCancelIndex,
  loadPersons,
  clickResetFaces,
  isIndexing,
});

</script>

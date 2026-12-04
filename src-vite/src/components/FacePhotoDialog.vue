<template>
  <ModalDialog class="w-[1100px] h-[min(820px,94dvh)]" :title="face.file_name" @cancel="close">
    <div class="mb-2 flex flex-wrap items-center gap-2 shrink-0">
      <p class="flex-1 text-xs text-base-content/60">{{ $t('face_review.photo_hint') }}</p>
      <button type="button" class="t-button-default" :disabled="!context" :title="$t('image_viewer.toolbar.zoom_out')" @click="image?.zoomOut()">−</button>
      <span class="text-xs tabular-nums w-10 text-center">{{ Math.round(scale * 100) }}%</span>
      <button type="button" class="t-button-default" :disabled="!context" :title="$t('image_viewer.toolbar.zoom_in')" @click="image?.zoomIn()">+</button>
      <button type="button" class="t-button-default" :disabled="!context" @click="image?.zoomToFit()">{{ $t('face_review.fit_photo') }}</button>
      <button type="button" class="t-button-default" :disabled="!context" @click="image?.zoomActual()">100%</button>
    </div>
    <div class="relative flex-1 min-h-0 rounded-box overflow-hidden bg-base-300">
      <p v-if="loading" class="absolute inset-0 flex items-center justify-center">{{ $t('tooltip.loading') }}</p>
      <div v-else-if="error" role="alert" class="absolute inset-0 flex flex-col items-center justify-center gap-3 p-4">
        <p>{{ error }}</p><button type="button" class="t-button-default" @click="load">{{ $t('face_review.retry_photo') }}</button>
      </div>
      <ImageView v-else-if="context" ref="image" :key="`${libraryId}:${face.id}`"
        :filePath="context.file.file_path" :fileId="context.file.id" :fileType="context.file.file_type"
        :fileVersion="context.file.modified_at || 0" :imageWidth="context.file.width || 0" :imageHeight="context.file.height || 0"
        :originalUnavailable="isOriginalUnavailable(context.file)" :thumbnailSrc="context.file.thumbnail || ''"
        :showThumbnailPlaceholder="true" :suppressAutoNavigator="true" :isZoomFit="true"
        :reviewFaceHighlight="{ faceId: face.id, fileId: face.file_id, region: showHighlight ? context.region : null }"
        @scale="scale = Number($event.displayScale ?? $event.scale ?? 1)" />
    </div>
    <div class="mt-3 flex items-center justify-between gap-3 shrink-0">
      <label v-if="context?.region" class="flex items-center gap-2 text-sm">
        <input v-model="showHighlight" type="checkbox" class="checkbox checkbox-sm" />{{ $t('face_review.show_face_highlight') }}
      </label>
      <span v-else-if="context" class="text-xs text-base-content/60">{{ $t('face_review.no_face_location') }}</span>
      <button type="button" class="t-button-primary ml-auto" @click="close">{{ $t('face_review.back_to_review') }}</button>
    </div>
  </ModalDialog>
</template>
<script setup lang="ts">
import { ref, watch, onMounted, onUnmounted } from 'vue';
import ModalDialog from '@/components/ModalDialog.vue';
import ImageView from '@/components/Image.vue';
import { getFacePhotoContext } from '@/common/api';
import { libConfig } from '@/common/config';
import { isOriginalUnavailable } from '@/common/availability';
import { contextMatchesFace, type FacePhotoContext } from '@/common/facePhoto';
import type { ReviewFace } from '@/common/faceReview';
import { useUIStore } from '@/stores/uiStore';
const props = defineProps<{ face: ReviewFace; libraryId: string }>();
const emit = defineEmits(['close']);
const ui = useUIStore();
const image = ref<any>(null);
const context = ref<FacePhotoContext | null>(null);
const loading = ref(true);
const error = ref('');
const showHighlight = ref(true);
const scale = ref(1);
let request = 0;
let disposed = false;
async function load() {
  const seq = ++request;
  loading.value = true; context.value = null; error.value = '';
  try {
    const result = await getFacePhotoContext(props.libraryId, props.face.id);
    if (disposed || seq !== request || props.libraryId !== libConfig._libraryId) return;
    if (!contextMatchesFace(result, props.face)) throw new Error('This face or photo changed. Close the photo and refresh the review.');
    context.value = result;
  } catch (e) {
    if (!disposed && seq === request && props.libraryId === libConfig._libraryId) error.value = String(e);
  } finally { if (!disposed && seq === request) loading.value = false; }
}
function close() { emit('close'); }
function key(event: KeyboardEvent) {
  if (event.key === 'Escape' && ui.isInputActive('FacePhoto')) { event.preventDefault(); event.stopImmediatePropagation(); close(); }
}
watch(() => libConfig._libraryId, close);
onMounted(() => { ui.pushInputHandler('FacePhoto'); window.addEventListener('keydown', key); void load(); });
onUnmounted(() => { disposed = true; request++; ui.removeInputHandler('FacePhoto'); window.removeEventListener('keydown', key); });
</script>

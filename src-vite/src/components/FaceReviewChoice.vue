<template>
  <button type="button" role="checkbox" :aria-checked="checked" :disabled="disabled" @click="$emit('toggle')"
    class="flex items-center gap-2 text-left cursor-pointer disabled:cursor-default disabled:opacity-50 focus-visible:outline-2 focus-visible:outline-primary rounded-sm">
    <span aria-hidden="true" class="size-5 shrink-0 rounded-sm border flex items-center justify-center"
      :class="checked ? 'border-primary bg-primary text-primary-content' : 'border-base-content/30'">
      <svg v-if="checked" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" class="size-4">
        <path d="m5 12 4 4L19 6" />
      </svg>
    </span>
    <span>{{ label }}</span>
  </button>
</template>
<script setup lang="ts">
defineProps<{ checked: boolean; disabled?: boolean; label: string }>();
defineEmits(['toggle']);
</script>

<script setup lang="ts">
// A chip that a click removes; the label names that action: a filter in force, beside a heading.
import { X } from '@lucide/vue';

const props = defineProps<{ label: string }>();
</script>

<template>
  <button
    type="button"
    :aria-label="props.label"
    class="inline-flex h-6 cursor-pointer items-center gap-1 rounded-md bg-chip-off pr-1.5 pl-2 text-12 font-medium text-text hov:bg-press press:bg-press-strong focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-indicator"
  >
    <slot />
    <X class="size-3" :stroke-width="2.4" aria-hidden="true" />
  </button>
</template>

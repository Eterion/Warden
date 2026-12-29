<script setup lang="ts">
// A command (or a setting's or variable's name) that a click copies: a check in place of the copy icon says so for a
// moment, and to screen readers too. A copy that did not work is said beside it.
import { Check, Copy } from '@lucide/vue';
import { useTimeoutFn } from '@vueuse/core';
import { ref } from 'vue';

const props = defineProps<{ text: string }>();
const SHOWS_MS = 2000;
const result = ref<'copied' | 'failed' | null>(null);
const { start } = useTimeoutFn(() => (result.value = null), SHOWS_MS, { immediate: false });

async function copy(): Promise<void> {
  try {
    await navigator.clipboard.writeText(props.text);
    result.value = 'copied';
  } catch {
    result.value = 'failed';
  }
  start();
}
</script>

<template>
  <span class="inline-flex max-w-full min-w-0 flex-wrap items-center gap-x-2">
    <button
      type="button"
      :aria-label="`Copy ${props.text}`"
      class="inline-flex min-h-7 max-w-full cursor-pointer items-center gap-2 rounded-lg bg-chip-off px-2 py-1 text-left text-chip-off-text hov:bg-press press:bg-press-strong focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-indicator"
      @click="copy"
    >
      <span class="min-w-0 font-mono text-12 wrap-anywhere">{{ props.text }}</span>
      <component :is="result === 'copied' ? Check : Copy" aria-hidden="true" class="size-3.5 shrink-0 text-icon" />
    </button>
    <span role="status" :class="result === 'failed' ? 'text-12 text-secondary' : 'sr-only'">{{
      result === 'copied' ? 'Copied' : result === 'failed' ? 'Could not be copied' : ''
    }}</span>
  </span>
</template>

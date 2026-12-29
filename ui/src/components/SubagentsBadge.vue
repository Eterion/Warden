<script setup lang="ts">
// A session's subagents: the robot and their count. Hovering or focusing it lists their types.
import { Bot } from '@lucide/vue';
import WTooltip from './WTooltip.vue';

const props = defineProps<{ label: string; count: number }>();
</script>

<template>
  <WTooltip :text="props.label" as-child>
    <button
      type="button"
      :aria-label="props.label"
      class="-my-1 inline-flex min-w-6 cursor-default items-center gap-1.5 rounded-sm py-1 text-secondary focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-indicator"
    >
      <Bot class="size-3.5 text-icon" aria-hidden="true" />{{ props.count }}
    </button>
  </WTooltip>
</template>

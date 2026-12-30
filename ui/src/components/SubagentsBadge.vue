<script setup lang="ts">
// A session's subagents: the robot and their count. Hovering or focusing it says how many of each type.
import { Bot } from '@lucide/vue';
import { computed } from 'vue';
import type { Session } from '../api';
import { subagentsLabel } from '../sessions';
import { subagentsTip } from '../tips';
import WTooltip from './WTooltip.vue';

const props = defineProps<{ session: Session }>();
const label = computed(() => subagentsLabel(props.session));
</script>

<template>
  <WTooltip :text="label" :card="() => subagentsTip(props.session)" as-child>
    <button
      type="button"
      :aria-label="label"
      class="-my-1 inline-flex min-w-6 cursor-default items-center gap-1.5 rounded-sm py-1 text-secondary focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-indicator"
    >
      <Bot class="size-3.5 text-icon" aria-hidden="true" />{{ props.session.subagents.length }}
    </button>
  </WTooltip>
</template>

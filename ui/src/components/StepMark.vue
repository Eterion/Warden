<script setup lang="ts">
// How far a stage or a step of a work item is, in its stage's colour: a stage is a filled disc with a check once done, a
// ring with a dot while under way and an empty ring before it; a step is the same without the weight. Decoration: the
// words beside it say the same.
import type { WorkStage } from '../api';

const props = defineProps<{ stage: WorkStage; state: 'done' | 'now' | 'todo'; size: 'stage' | 'step' }>();
const COLOUR: Record<WorkStage, string> = {
  notStarted: 'text-control',
  plan: 'text-stage-plan',
  build: 'text-stage-build',
  test: 'text-stage-test',
  release: 'text-stage-release',
};
</script>

<template>
  <svg
    :class="['size-4 shrink-0', props.state === 'todo' ? 'text-control' : COLOUR[props.stage]]"
    viewBox="0 0 16 16"
    fill="none"
    stroke="currentColor"
    aria-hidden="true"
    :data-mark="props.state"
  >
    <template v-if="props.state === 'done'">
      <circle v-if="props.size === 'stage'" cx="8" cy="8" r="8" fill="currentColor" stroke="none" />
      <path
        :d="props.size === 'stage' ? 'm4.8 8.3 2.2 2.2 4.3-4.7' : 'm3.6 8.4 2.9 2.9 5.9-6.4'"
        :class="props.size === 'stage' && 'stroke-panel'"
        stroke-width="1.8"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
    </template>
    <template v-else>
      <circle cx="8" cy="8" :r="props.size === 'stage' ? 7 : 5.2" :stroke-width="props.size === 'stage' ? 2 : 1.6" />
      <circle
        v-if="props.state === 'now'"
        cx="8"
        cy="8"
        :r="props.size === 'stage' ? 3.5 : 2.4"
        fill="currentColor"
        stroke="none"
      />
    </template>
  </svg>
</template>

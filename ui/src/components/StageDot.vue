<script setup lang="ts">
// A stage's colour as a dot beside its name, the colour its pills fill with. Decoration: the name says it.
import type { WorkStage } from '../api';

const props = defineProps<{ stage: WorkStage }>();
const DOT: Record<WorkStage, string> = {
  notStarted: 'bg-icon',
  plan: 'bg-stage-plan',
  build: 'bg-stage-build',
  test: 'bg-stage-test',
  release: 'bg-stage-release',
};
</script>

<template>
  <span aria-hidden="true" :class="['size-2.5 shrink-0 rounded-full', DOT[props.stage]]"></span>
</template>

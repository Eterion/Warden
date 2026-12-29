<script setup lang="ts">
// Where a work item stands: its state's own name in DevOps, on a pill that fills up from the plan to the release in the
// stage's colour. The caller's column sets the width.
import type { WorkStage } from '../api';

const props = defineProps<{ stage: WorkStage; state: string }>();
const FILL: Record<WorkStage, string> = {
  notStarted: 'w-0',
  plan: 'w-1/4 bg-stage-plan-fill',
  build: 'w-2/4 bg-stage-build-fill',
  test: 'w-3/4 bg-stage-test-fill',
  release: 'w-full bg-stage-release-fill',
};
</script>

<template>
  <span
    class="relative flex h-6 min-w-0 items-center overflow-hidden rounded-md bg-row-press px-2 text-12 font-medium text-text"
    :data-stage="props.stage"
  >
    <span aria-hidden="true" :class="['absolute inset-y-0 left-0', FILL[props.stage]]"></span>
    <span class="relative truncate">{{ props.state }}</span>
  </span>
</template>

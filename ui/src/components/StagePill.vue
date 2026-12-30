<script setup lang="ts">
// Where a work item stands: its state's own name in DevOps, on a pill that fills up from the plan to the release in the
// stage's colour. The caller's column sets the width; in a narrow list, or `short`, the stage's own word stands for the
// state, which screen readers still hear.
import type { WorkStage } from '../api';

const props = defineProps<{ stage: WorkStage; state: string; short?: boolean }>();
const FILL: Record<WorkStage, string> = {
  notStarted: 'w-0',
  plan: 'w-1/4 bg-stage-plan-fill',
  build: 'w-2/4 bg-stage-build-fill',
  test: 'w-3/4 bg-stage-test-fill',
  release: 'w-full bg-stage-release-fill',
};
const WORD: Record<WorkStage, string> = {
  notStarted: 'To do',
  plan: 'Plan',
  build: 'Build',
  test: 'Test',
  release: 'Release',
};
</script>

<template>
  <span
    class="relative flex h-6 min-w-0 items-center overflow-hidden rounded-md bg-row-press px-2 text-12 font-medium text-text"
    :data-stage="props.stage"
  >
    <span aria-hidden="true" :class="['absolute inset-y-0 left-0', FILL[props.stage]]"></span>
    <span :class="props.short ? 'sr-only' : 'work-state relative truncate'" data-state-name>{{ props.state }}</span>
    <span :class="['relative', !props.short && 'work-stage']" aria-hidden="true">{{ WORD[props.stage] }}</span>
  </span>
</template>

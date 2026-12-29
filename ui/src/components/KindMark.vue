<script setup lang="ts">
// A work item's type as Azure DevOps shows it: a red bug, a purple trophy for a feature, a blue book for a story; a task
// and any other type in grey. It stands before the number and title, and its name, when given,
// is read out.
import { BookOpen, Bug, ClipboardList, SquareCheckBig, Trophy } from '@lucide/vue';
import type { WorkKind } from '../api';

const props = defineProps<{ kind: WorkKind; name?: string }>();
const LOOK = {
  bug: { icon: Bug, colour: 'text-kind-bug' },
  feature: { icon: Trophy, colour: 'text-kind-feature' },
  story: { icon: BookOpen, colour: 'text-kind-story' },
  task: { icon: SquareCheckBig, colour: 'text-icon' },
  other: { icon: ClipboardList, colour: 'text-icon' },
};
</script>

<template>
  <span
    :role="props.name ? 'img' : undefined"
    :aria-label="props.name"
    :aria-hidden="props.name ? undefined : 'true'"
    class="inline-flex shrink-0"
    :data-kind="props.kind"
  >
    <component :is="LOOK[props.kind].icon" :class="['size-4', LOOK[props.kind].colour]" aria-hidden="true" />
  </span>
</template>

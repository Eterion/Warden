<script setup lang="ts">
// A work item's type as Azure DevOps shows it: a red bug, a purple trophy for a feature, a blue book for a story, an
// orange plane for a release, yellow headphones for support and a yellow clipboard for a task; a glitch is a fire in a
// warmer red, so it stands apart from a bug, and any other type a grey page. It stands before the number and title, and its name, when given, is read out.
import { BookOpen, Bug, ClipboardCheck, FileText, Flame, Headphones, Plane, Trophy } from '@lucide/vue';
import type { WorkKind } from '../api';

const props = defineProps<{ kind: WorkKind; name?: string }>();
const LOOK = {
  bug: { icon: Bug, colour: 'text-kind-bug' },
  glitch: { icon: Flame, colour: 'text-kind-glitch' },
  feature: { icon: Trophy, colour: 'text-kind-feature' },
  story: { icon: BookOpen, colour: 'text-kind-story' },
  task: { icon: ClipboardCheck, colour: 'text-kind-task' },
  release: { icon: Plane, colour: 'text-kind-release' },
  support: { icon: Headphones, colour: 'text-kind-task' },
  other: { icon: FileText, colour: 'text-icon' },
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

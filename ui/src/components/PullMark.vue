<script setup lang="ts">
// A pull request's state as its icon: open in blue, a draft dashed and grey, merged in green. Decoration: the words
// beside it say the same.
import { GitMerge, GitPullRequest, GitPullRequestDraft } from '@lucide/vue';
import type { WorkPull } from '../api';

const props = defineProps<{ state: WorkPull['state'] }>();
const OPEN = { icon: GitPullRequest, colour: 'text-state-open' };
const LOOK = {
  draft: { icon: GitPullRequestDraft, colour: 'text-icon' },
  review: OPEN,
  approved: OPEN,
  changes: OPEN,
  merged: { icon: GitMerge, colour: 'text-state-done' },
};
</script>

<template>
  <component :is="LOOK[props.state].icon" :class="['size-4', LOOK[props.state].colour]" aria-hidden="true" />
</template>

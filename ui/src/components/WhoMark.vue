<script setup lang="ts">
// Who has a work item, as a small mark beside the name: a person's initial, the user as a figure, or a dashed ring for
// no one. Decoration: the name says it.
import { UserRound } from '@lucide/vue';

const props = defineProps<{ name: string | null; you?: boolean }>();
</script>

<template>
  <span
    aria-hidden="true"
    :class="[
      'inline-flex size-5 shrink-0 items-center justify-center rounded-full text-11 font-medium',
      props.you || props.name ? 'bg-chip-off text-chip-off-text' : 'border border-dashed border-control-press',
    ]"
  >
    <UserRound v-if="props.you" class="size-3" />
    <template v-else>{{ props.name?.[0]?.toUpperCase() }}</template>
  </span>
</template>

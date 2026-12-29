<script setup lang="ts">
// An account's current sessions as state icons and counts, the one waiting for you in amber. Nothing when there are none.
import { computed } from 'vue';
import { nowLabel, type Tally } from '../sessions';
import StateIcon from './StateIcon.vue';

const props = defineProps<{ tally: Tally }>();
const label = computed(() => nowLabel(props.tally));
const items = computed(() =>
  (['waiting', 'working', 'idle'] as const)
    .filter((s) => props.tally[s] > 0)
    .map((s) => ({ state: s, n: props.tally[s] })),
);
</script>

<template>
  <span
    v-if="label"
    role="img"
    :aria-label="label"
    :title="label"
    class="inline-flex h-5 items-center gap-2.5 text-13 font-medium whitespace-nowrap text-secondary tabular-nums"
  >
    <span
      v-for="x in items"
      :key="x.state"
      :class="['inline-flex items-center gap-1', x.state === 'waiting' && 'text-attn']"
    >
      <StateIcon :state="x.state" size="sm" />{{ x.n }}
    </span>
  </span>
</template>

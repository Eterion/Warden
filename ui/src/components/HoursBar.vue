<script setup lang="ts">
// Hours drawn to a scale: what it took in grey, on the pale length of its estimate; the part it stayed under in green,
// the part it went over in red, past where the estimate ends. Decoration: the figures beside it say the same.
import { computed } from 'vue';
import { hoursParts, type HoursPart, type HoursView } from '../work';

const props = defineProps<{
  value: HoursView;
  /** The hours its whole width stands for, the same for every bar it is compared with. */
  scale: number;
}>();
const parts = computed(() => hoursParts(props.value));
const length = computed(() => parts.value.reduce((all, p) => all + p.hours, 0));
const FILL: Record<HoursPart['kind'], string> = {
  actual: 'bg-bar-idle',
  under: 'bg-bar-low',
  over: 'bg-bar-high',
  estimate: 'bg-hours-estimate',
};
</script>

<template>
  <span aria-hidden="true" data-hours-bar>
    <span
      class="flex h-2 min-w-1 gap-0.5 overflow-hidden rounded-r-xs"
      :style="{ width: `${(length / props.scale) * 100}%` }"
    >
      <span
        v-for="p in parts"
        :key="p.kind"
        :class="['h-full min-w-0.5', FILL[p.kind]]"
        :style="{ flex: `${p.hours} 1 0%` }"
        :data-part="p.kind"
      ></span>
    </span>
  </span>
</template>

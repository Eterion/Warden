<script setup lang="ts">
// The hours of a step or a stage, as the last two cells of its row: a small bar on the scale of all the steps, then how
// far it is from the estimate and one figure: what it took, of its estimate while the two are not compared.
import { computed } from 'vue';
import { hoursFigure, hoursWords, offText, type HoursView } from '../work';
import HoursBar from './HoursBar.vue';

const props = defineProps<{
  value: HoursView;
  /** The hours a whole bar stands for; a stage of several steps has no bar, it would dwarf theirs. */
  scale?: number;
}>();
const some = computed(() => props.value.estimate !== null || props.value.worked !== null);
const figure = computed(() => hoursFigure(props.value));
</script>

<template>
  <span class="flex h-5 items-center">
    <HoursBar v-if="some && props.scale" class="w-full" :value="props.value" :scale="props.scale" />
  </span>
  <span class="pl-3 text-right whitespace-nowrap tabular-nums">
    <template v-if="some">
      <span class="sr-only" data-hours>{{ hoursWords(props.value) }}</span>
      <span aria-hidden="true">
        <span v-if="props.value.off" :class="['mr-2.5', props.value.off > 0 ? 'text-danger' : 'text-ok']" data-off>{{
          offText(props.value.off)
        }}</span
        ><span data-figure
          ><span :class="!props.scale && 'font-semibold'">{{ figure[0] }}</span
          ><span class="text-secondary">{{ figure[1] }}</span></span
        >
      </span>
    </template>
  </span>
</template>

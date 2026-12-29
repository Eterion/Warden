<script setup lang="ts">
// The hours of a step or a stage, as cells of the columns its row shares with the others: a bar on the scale of all the
// steps, how far it is from the estimate, and one figure: what it took, of its estimate while the two are not compared.
import { computed } from 'vue';
import { hoursFigure, hoursWords, offText, type HoursView } from '../work';
import HoursBar from './HoursBar.vue';

const props = defineProps<{
  value: HoursView;
  /** The hours a whole bar stands for; a stage's total has no bar, it would dwarf its steps'. */
  scale?: number;
  /** A stage's figures stand out from its steps'. */
  total?: boolean;
}>();
const figure = computed(() => hoursFigure(props.value));
</script>

<template>
  <span v-if="props.value.estimate !== null || props.value.worked !== null" class="contents tabular-nums" data-hours>
    <span class="sr-only">{{ hoursWords(props.value) }}</span>
    <HoursBar
      v-if="props.scale"
      class="work-hours-bar col-start-5 flex h-5 items-center self-start"
      :value="props.value"
      :scale="props.scale"
    />
    <span
      v-if="props.value.off"
      aria-hidden="true"
      :class="['work-cell work-extra col-start-6 text-right', props.value.off > 0 ? 'text-danger' : 'text-ok']"
      data-off
      >{{ offText(props.value.off) }}</span
    >
    <span
      aria-hidden="true"
      :class="[
        'work-cell text-right text-tertiary',
        props.value.off ? 'col-start-7' : props.scale ? 'col-start-6 col-end-8' : 'col-start-5 col-end-8',
      ]"
      data-figure
      ><span :class="props.total ? 'font-medium text-text' : 'text-secondary'">{{ figure[0] }}</span
      >{{ figure[1] }}</span
    >
  </span>
</template>

<script setup lang="ts">
// The whole time of the open work item: what it took and what it was to take, how the two compare, and a meter with the
// part of each stage in that stage's colour.
import { computed } from 'vue';
import WTooltip from '../components/WTooltip.vue';
import { dayText } from '../format';
import { store } from '../store';
import { actualTip } from '../tips';
import { hours, offWords, totalParts, type ItemHours, type StageView } from '../work';

const props = defineProps<{
  total: ItemHours;
  stages: StageView[];
  /** Since when Warden counts. */
  since: number | null;
}>();
const ACTUAL =
  'The time Claude and Codex worked on it, without the time they waited for you. Chats working at the same time add up.';

const parts = computed(() => totalParts(props.total, props.stages));
const named = computed(() => parts.value.filter((p) => p.name));
/** Nothing to measure with neither an estimate of the whole nor two parts. */
const meter = computed(() => (props.total.estimate !== null && !props.total.part) || parts.value.length > 1);
/** In percent: parts that add up to less than one would leave some of the meter empty. */
const sum = computed(() => parts.value.reduce((all, p) => all + p.hours, 0));
const FILL = {
  notStarted: 'bg-control',
  plan: 'bg-stage-plan',
  build: 'bg-stage-build',
  test: 'bg-stage-test',
  release: 'bg-stage-release',
  itself: 'work-hatch',
  left: 'bg-hours-estimate',
};
/** Where the estimate ends, once it took longer. */
const end = computed(() => {
  const { estimate, worked, part } = props.total;
  return estimate !== null && worked !== null && !part && worked > estimate ? (estimate / worked) * 100 : null;
});
</script>

<template>
  <div class="flex flex-col gap-2" data-time>
    <dl class="flex flex-wrap items-baseline gap-x-5 gap-y-1 tabular-nums">
      <div class="flex gap-1.5">
        <dt class="text-tertiary">Actual</dt>
        <dd>
          <WTooltip :text="ACTUAL" :card="actualTip" class="font-semibold" data-actual>{{
            props.total.worked === null ? 'None yet' : hours(props.total.worked)
          }}</WTooltip>
        </dd>
      </div>
      <div class="flex gap-1.5">
        <dt class="text-tertiary">Estimate</dt>
        <dd v-if="props.total.estimate !== null" class="font-semibold">{{ hours(props.total.estimate) }}</dd>
        <dd v-else class="text-tertiary">None</dd>
      </div>
      <div v-if="props.total.off !== null">
        <dt class="sr-only">Difference</dt>
        <dd :class="['font-semibold', props.total.off > 0 ? 'text-danger' : props.total.off < 0 && 'text-ok']" data-off>
          {{ offWords(props.total.off) }}
        </dd>
      </div>
      <div v-else-if="props.total.left !== null" class="flex gap-1.5">
        <dt class="text-tertiary">Left</dt>
        <dd class="font-semibold" data-left>{{ hours(props.total.left) }}</dd>
      </div>
    </dl>
    <template v-if="meter">
      <span aria-hidden="true" class="relative flex h-2" data-meter>
        <span class="flex w-full gap-0.5 overflow-hidden rounded-sm">
          <span
            v-for="p in parts"
            :key="p.key"
            :class="['min-w-0.5', FILL[p.key]]"
            :style="{ flex: `${(p.hours / sum) * 100} 1 0%` }"
            :data-part="p.key"
          ></span>
        </span>
        <span
          v-if="end !== null"
          class="absolute -inset-y-0.5 w-0.5 -translate-x-1/2 bg-bar-mark ring-2 ring-win"
          :style="{ left: `${end}%` }"
          data-end
        ></span>
      </span>
      <ul v-if="named.length" class="flex flex-wrap gap-x-5 gap-y-1 text-12 text-tertiary" data-time-parts>
        <li v-for="p in named" :key="p.key" class="flex items-center gap-1.5">
          <span aria-hidden="true" :class="['size-2 rounded-full', FILL[p.key]]"></span>{{ p.name }}
          <span class="text-secondary tabular-nums">{{ hours(p.hours) }}</span>
        </li>
      </ul>
    </template>
    <p v-if="props.total.part" class="text-12 text-tertiary">
      {{ `The estimate is for ${props.total.part.estimated} of ${props.total.part.steps} steps` }}
    </p>
    <p v-if="props.total.partial && props.since !== null" class="text-12 text-tertiary" data-since>
      {{ `Counted since ${dayText(props.since, store.now)}` }}
    </p>
  </div>
</template>

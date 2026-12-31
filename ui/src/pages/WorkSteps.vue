<script setup lang="ts">
// The steps of the open work item under their stages, all in sight. A stage of one step is one line, one of several its
// own line with their sum and the steps under it, and the stages ahead without any share the last line. Each step opens
// in DevOps (desktop app only).
import { computed } from 'vue';
import type { WorkStep } from '../api';
import StepMark from '../components/StepMark.vue';
import WorkHours from '../components/WorkHours.vue';
import WTooltip from '../components/WTooltip.vue';
import { stepTip } from '../tips';
import { hoursParts, SAID, stageHours, stepHours, stepText, whoName, type StageView } from '../work';

const props = defineProps<{ stages: StageView[]; opens: boolean }>();
const emit = defineEmits<{ open: [id: number] }>();

/** All the bars are on the scale of the longest. */
const scale = computed(() => {
  const long = (s: WorkStep) => hoursParts(stepHours(s)).reduce((all, p) => all + p.hours, 0);
  return Math.max(...props.stages.flatMap((s) => s.steps).map(long), 0) || 1;
});
const isEmpty = (s: StageView) => !s.steps.length && s.state === 'todo';
const ahead = computed(() => props.stages.filter(isEmpty));
const names = computed(() => new Intl.ListFormat('en').format(ahead.value.map((s) => s.name)));
const listed = computed(() =>
  props.stages
    .filter((s) => !isEmpty(s))
    .map((stage) => ({ stage, single: stage.steps.length === 1, hours: stageHours(stage) })),
);
/** Who has it, while it is still to do. */
const whoOf = (s: WorkStep) => (s.progress === 'done' ? null : whoName(s));

/** A line: what it is, then its hours, in the columns of the whole list. */
const ROW = 'col-span-full grid grid-cols-subgrid rounded-lg px-2.5 py-1 text-left';
const ACTS = 'cursor-pointer focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-indicator';
const FILL = {
  done: 'hov:bg-row-hover press:bg-row-press',
  now: 'hov:bg-press press:bg-press-strong',
  todo: 'hov:bg-row-hover press:bg-row-press',
};
</script>

<template>
  <div class="-mx-2.5 grid grid-cols-work-steps gap-y-2.5">
    <div
      v-for="{ stage, single, hours } in listed"
      :key="stage.key"
      class="col-span-full grid grid-cols-subgrid"
      :data-steps-of="stage.key"
    >
      <div v-if="!single" :class="ROW">
        <span class="flex min-w-0 gap-2.5">
          <span class="flex h-5 items-center"><StepMark size="stage" :stage="stage.key" :state="stage.state" /></span>
          <span class="min-w-0 pr-3">
            <span class="sr-only">{{ SAID[stage.state] }}</span
            ><span class="font-semibold">{{ stage.name }}</span>
            <span class="ml-1.5 text-tertiary tabular-nums">{{ stage.beside }}</span>
          </span>
        </span>
        <WorkHours v-if="hours.worked !== null" :value="{ ...hours, estimate: null }" />
      </div>
      <ul v-if="stage.steps.length" class="col-span-full grid grid-cols-subgrid">
        <li v-for="step in stage.steps" :key="step.id" class="col-span-full grid grid-cols-subgrid">
          <WTooltip
            :text="stepText(step, props.opens)"
            :card="() => stepTip(step, props.opens)"
            :disabled="!props.opens"
            as-child
          >
            <component
              :is="props.opens ? 'button' : 'div'"
              :type="props.opens ? 'button' : undefined"
              :class="[ROW, step.progress === 'now' && 'bg-chip-off', props.opens && [ACTS, FILL[step.progress]]]"
              :data-step="step.id"
              @click="props.opens && emit('open', step.id)"
            >
              <span :class="['flex min-w-0 gap-2.5', !single && 'pl-6.5']">
                <span class="flex h-5 items-center"
                  ><StepMark :size="single ? 'stage' : 'step'" :stage="stage.key" :state="step.progress"
                /></span>
                <span class="min-w-0 pr-3 wrap-break-word">
                  <span class="sr-only">{{ SAID[step.progress] }}</span
                  ><span v-if="single" class="mr-1.5 font-semibold">{{ stage.name }}</span>
                  <span
                    v-if="!stage.one"
                    :class="['mr-1.5', step.progress === 'now' ? 'font-medium text-text' : 'text-secondary']"
                    data-step-name
                    >{{ step.name }}</span
                  >
                  <span v-if="whoOf(step)" class="inline-block max-w-full text-12 text-secondary" data-step-who>{{
                    whoOf(step)
                  }}</span>
                </span>
              </span>
              <WorkHours :value="stepHours(step)" :scale="scale" />
            </component>
          </WTooltip>
        </li>
      </ul>
    </div>
    <p v-if="ahead.length" :class="[ROW, 'text-tertiary']" data-stages-ahead>
      <span class="col-span-full flex min-w-0 gap-2.5">
        <span class="flex h-5 items-center"><StepMark size="stage" :stage="ahead[0]!.key" state="todo" /></span>
        <span
          ><span class="font-semibold">{{ names }}</span> <span class="ml-1.5">Nothing planned yet</span></span
        >
      </span>
    </p>
  </div>
</template>

<script setup lang="ts">
// What happened to a work item, the newest first: each with its mark, what it is about in firm text and when, on a line
// that runs from one to the next. Only the last few show, and a button under them shows the rest.
import { CirclePlus, UserRound } from '@lucide/vue';
import { computed, ref } from 'vue';
import type { WorkEvent } from '../api';
import { exactTime } from '../format';
import { store } from '../store';
import { eventWords, stamp } from '../work';
import PullMark from './PullMark.vue';
import StageDot from './StageDot.vue';
import StepMark from './StepMark.vue';
import WButton from './WButton.vue';
import WTooltip from './WTooltip.vue';

const props = defineProps<{ events: WorkEvent[] }>();
const FEW = 4;
const all = ref(false);
/** A single one more is shown: the button would take its room. */
const more = computed(() => (props.events.length > FEW + 1 ? props.events.length - FEW : 0));
const shown = computed(() =>
  (all.value || !more.value ? props.events : props.events.slice(0, FEW)).map((e) => ({ e, words: eventWords(e) })),
);
</script>

<template>
  <div>
    <ul data-activity>
      <li v-for="({ e, words }, n) in shown" :key="n" class="relative flex gap-2.5 pb-3">
        <span
          v-if="n < shown.length - 1"
          aria-hidden="true"
          class="absolute top-5 bottom-0 left-2 w-px -translate-x-1/2 bg-divider-strong"
        ></span>
        <span class="mt-0.5 inline-flex size-4 shrink-0 items-center justify-center" aria-hidden="true">
          <PullMark v-if="e.pullRequest !== null" :state="e.kind === 'pullMerged' ? 'merged' : 'review'" />
          <StepMark
            v-else-if="e.kind === 'step'"
            :stage="e.stage ?? 'build'"
            :state="e.progress ?? 'now'"
            size="step"
          />
          <CirclePlus v-else-if="e.kind === 'created'" class="size-4 text-icon" />
          <StageDot v-else-if="e.stage" :stage="e.stage" />
          <UserRound v-else class="size-4 text-icon" />
        </span>
        <span class="min-w-0 flex-auto text-secondary">
          <span class="text-pretty wrap-break-word"
            ><span class="font-medium text-text">{{ words.what }}</span
            >{{ words.how && ` ${words.how}` }}</span
          >
          <span v-if="words.more" class="block text-12 text-tertiary">{{ words.more }}</span>
        </span>
        <WTooltip
          :text="exactTime(e.at, store.now)"
          class="shrink-0 self-start whitespace-nowrap text-tertiary tabular-nums"
          >{{ stamp(e.at, store.now) }}</WTooltip
        >
      </li>
    </ul>
    <WButton v-if="more" variant="quiet" size="sm" class="-ml-2" :aria-expanded="all" data-more @click="all = !all">{{
      all ? 'Show less' : `Show ${more} more`
    }}</WButton>
  </div>
</template>

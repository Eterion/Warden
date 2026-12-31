<script setup lang="ts">
// What happened to a work item, the newest first, a line each on a timeline of dots. What moved the item on stands out:
// a larger dot in its stage's colour and firm words; the rest is small and grey. Who did it, the change's name and the
// exact time are in the line's card. Only the last few show, and a button under them shows the rest.
import { computed, ref } from 'vue';
import type { WorkEvent, WorkPull } from '../api';
import { store } from '../store';
import { eventTip } from '../tips';
import { eventText, eventWords, monthStamp } from '../work';
import StageDot from './StageDot.vue';
import WButton from './WButton.vue';
import WTooltip from './WTooltip.vue';

/** `pulls`: the item's, for the branch of those in what happened. `opens`: a pull request's line opens it. */
const props = defineProps<{ events: WorkEvent[]; pulls: WorkPull[]; opens: boolean }>();
const emit = defineEmits<{ open: [pullRequest: number] }>();
const FEW = 6;
const all = ref(false);
/** A single one more is shown: the button would take its room. */
const more = computed(() => (props.events.length > FEW + 1 ? props.events.length - FEW : 0));
const shown = computed(() =>
  (all.value || !more.value ? props.events : props.events.slice(0, FEW)).map((e) => {
    const pull = props.pulls.find((p) => p.id === e.pullRequest) ?? null;
    return { e, pull, words: eventWords(e, pull), acts: props.opens && !!pull };
  }),
);
</script>

<template>
  <div>
    <ul class="-mx-2" data-activity>
      <li v-for="({ e, pull, words, acts }, n) in shown" :key="n" class="relative">
        <span
          v-if="shown.length > 1"
          aria-hidden="true"
          :class="[
            'absolute left-3 w-0.5 bg-divider-strong',
            n === 0 ? 'top-1/2' : 'top-0',
            n === shown.length - 1 ? 'bottom-1/2' : 'bottom-0',
          ]"
        ></span>
        <WTooltip
          :text="eventText(e, pull, store.now) + (acts ? '\nOpens in Azure DevOps' : '')"
          :card="() => eventTip(e, pull, store.now, acts)"
          as-child
        >
          <button
            type="button"
            :class="[
              'group relative grid h-6.5 w-full grid-cols-work-log items-center rounded-lg px-2 text-left focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-indicator',
              acts ? 'cursor-pointer hov:bg-row-hover press:bg-row-press' : 'cursor-default',
            ]"
            @click="acts && emit('open', pull!.id)"
          >
            <span aria-hidden="true" class="flex size-2.5 items-center justify-center">
              <StageDot v-if="words.state && e.stage" :stage="e.stage" />
              <span v-else class="size-1.5 rounded-full bg-icon"></span>
            </span>
            <span class="truncate pr-2 pl-3 text-secondary"
              ><span v-if="words.state" class="font-semibold text-text">{{ words.state }}</span
              >{{ words.text }}</span
            >
            <span class="text-12 whitespace-nowrap text-tertiary tabular-nums group-press:text-secondary">{{
              monthStamp(e.at, store.now)
            }}</span>
          </button>
        </WTooltip>
      </li>
    </ul>
    <WButton
      v-if="more"
      variant="quiet"
      size="sm"
      class="mt-1 ml-3.5"
      :aria-expanded="all"
      data-more
      @click="all = !all"
      >{{ all ? 'Show less' : `Show ${more} more` }}</WButton
    >
  </div>
</template>

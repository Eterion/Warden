<script setup lang="ts">
// A row of the DevOps page: what the item is, where it stands, who has it and for how long it has been so, or how long a
// chat of it has waited for the user. The whole row is a link that opens the item beside the list, and its tooltip says
// what goes on in it now, what the columns cut short and what the item is in. In a tree the row hangs from the one it is under, and one with
// something under it has a button before it that folds that.
import { ChevronDown, ChevronRight } from '@lucide/vue';
import { computed, useTemplateRef } from 'vue';
import type { WorkItem } from '../api';
import KindMark from '../components/KindMark.vue';
import StagePill from '../components/StagePill.vue';
import WhoMark from '../components/WhoMark.vue';
import WorkTreeLines from '../components/WorkTreeLines.vue';
import WTooltip from '../components/WTooltip.vue';
import { store } from '../store';
import { inFull, itemTip } from '../tips';
import type { WorkLine } from '../tree';
import { howLong, isLong, pullsText, tasksText, whole, type Holder } from '../work';

const props = defineProps<{
  item: WorkItem;
  has: Holder;
  href: string;
  open: boolean;
  /** What it is in. */
  parent: WorkItem | null;
  /** Its place in a tree. */
  line?: WorkLine;
  folded?: boolean;
}>();
const emit = defineEmits<{ fold: [] }>();
const since = computed(() => props.has.waits ?? props.item.since);
const firm = computed(() => props.has.waits !== null || (since.value !== null && isLong(since.value, store.now)));
const quiet = computed(() => !!props.line?.quiet);
/** Items are under it, or it says what it has elsewhere. */
const heads = computed(() => !!props.line?.holds && !props.line.tasksOnly);
/** What it does not say itself, for its tooltip. */
const row = useTemplateRef<HTMLElement>('row');
function card() {
  const seen = (what: string) => inFull(row.value?.querySelector(what));
  const more = seen('[data-open-tasks]');
  return itemTip(props.item, store.now, props.has, props.parent, {
    title: seen('[data-title]'),
    state: seen('[data-state-name]'),
    who: seen('[data-holder]'),
    parent: !!props.line?.depth,
    // In a tree they are rows of their own.
    tasks: more || !!props.line?.holds,
    pulls: more && !props.item.tasks,
  });
}
/** A task in its item is lighter than an item. */
const step = computed(() => !!props.line?.step);
const NAME = { quiet: 'font-medium text-secondary', heads: 'font-semibold text-text', step: 'text-text' };
const name = computed(() =>
  quiet.value ? NAME.quiet : heads.value ? NAME.heads : step.value ? NAME.step : 'font-medium text-text',
);
const fill = computed(() => {
  if (props.open) return 'bg-chip-off hov:bg-press press:bg-press-strong';
  if (heads.value && !props.line?.depth) return 'bg-row-hover hov:bg-row-press press:bg-press';
  return 'hov:bg-row-hover press:bg-row-press';
});
</script>

<template>
  <li ref="row" class="work-tree relative">
    <button
      v-if="props.line?.holds"
      type="button"
      :aria-expanded="!props.folded"
      :aria-label="`What is under ${props.item.title}`"
      :style="{ '--depth': props.line.depth }"
      :class="[
        'work-fold absolute z-1 inline-flex size-6 cursor-pointer items-center justify-center rounded-md text-icon hov:bg-press hov:text-text press:bg-press-strong focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-indicator',
        step ? 'top-1.5' : 'top-2.5',
      ]"
      data-fold
      @click="emit('fold')"
    >
      <component :is="props.folded ? ChevronRight : ChevronDown" class="size-3.5" aria-hidden="true" />
    </button>
    <WTooltip :text="whole(props.item, store.now, props.has, props.parent)" :card="card" as-child>
      <a
        :href="props.href"
        :aria-current="props.open ? 'true' : undefined"
        :class="[
          'grid grid-cols-work items-center gap-x-3 pr-4 text-13 text-secondary focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-indicator',
          props.line ? 'pl-2' : 'pl-4',
          step ? 'min-h-9' : 'min-h-11',
          fill,
        ]"
        :data-item="props.item.id"
      >
        <span :class="['flex min-w-0 items-center self-stretch', quiet && 'col-span-full']">
          <template v-if="props.line">
            <WorkTreeLines
              :depth="props.line.depth"
              :rails="props.line.rails"
              :last="props.line.last"
              :long="!props.line.holds"
            />
            <!-- The fold button's place. -->
            <span class="w-7 shrink-0"></span>
          </template>
          <span class="flex min-w-0 items-center gap-2.5">
            <KindMark :kind="props.item.kind" :name="props.item.typeName" />
            <span :class="['work-number shrink-0 tabular-nums', props.open ? 'text-secondary' : 'text-tertiary']">{{
              props.item.id
            }}</span>
            <span :class="['truncate', name]" data-title>{{ props.item.title }}</span>
            <span
              v-if="props.line?.under"
              :class="['shrink-0 tabular-nums', props.open ? 'text-secondary' : 'text-tertiary']"
              data-under
              >{{ props.line.under }}</span
            >
            <span
              v-else-if="!quiet && (props.item.tasks || props.item.pullsWaiting)"
              :class="['work-tasks shrink-0 text-12', props.open ? 'text-secondary' : 'text-tertiary']"
              data-open-tasks
              >{{ props.item.tasks ? tasksText(props.item.tasks) : pullsText(props.item.pullsWaiting) }}</span
            >
          </span>
        </span>
        <template v-if="!quiet">
          <StagePill :stage="props.item.stage" :state="props.item.state" />
          <span class="flex min-w-0 items-center gap-2">
            <WhoMark :name="props.item.assignee" :you="props.has.you" :works="props.has.works" />
            <span :class="['work-who truncate', props.has.you && 'font-medium text-text']" data-holder>{{
              props.has.name
            }}</span>
          </span>
          <span
            :class="[
              'text-right whitespace-nowrap tabular-nums',
              firm ? 'font-medium text-text' : props.open ? 'text-secondary' : 'text-tertiary',
            ]"
            >{{ since === null ? '' : howLong(since, store.now) }}</span
          >
        </template>
      </a>
    </WTooltip>
  </li>
</template>

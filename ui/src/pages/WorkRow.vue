<script setup lang="ts">
// A row of the DevOps page: what the item is, where it stands, who has it and for how long it has been so, or how long a
// chat of it has waited for the user. The whole row is a link that opens the item beside the list, and its tooltip says what the columns cut short.
import { computed } from 'vue';
import type { WorkItem } from '../api';
import KindMark from '../components/KindMark.vue';
import StagePill from '../components/StagePill.vue';
import WhoMark from '../components/WhoMark.vue';
import WTooltip from '../components/WTooltip.vue';
import { store } from '../store';
import { howLong, isLong, pullsText, tasksText, whole, type Holder } from '../work';

const props = defineProps<{ item: WorkItem; has: Holder; href: string; open: boolean }>();
const since = computed(() => props.has.waits ?? props.item.since);
const firm = computed(() => props.has.waits !== null || (since.value !== null && isLong(since.value, store.now)));
</script>

<template>
  <li>
    <WTooltip :text="whole(props.item, store.now, props.has)" as-child>
      <a
        :href="props.href"
        :aria-current="props.open ? 'true' : undefined"
        :class="[
          'grid min-h-11 grid-cols-work items-center gap-x-3 px-4 text-13 text-secondary focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-indicator',
          props.open ? 'bg-chip-off hov:bg-press press:bg-press-strong' : 'hov:bg-row-hover press:bg-row-press',
        ]"
        :data-item="props.item.id"
      >
        <span class="flex min-w-0 items-center gap-2.5">
          <KindMark :kind="props.item.kind" :name="props.item.typeName" />
          <span :class="['work-number shrink-0 tabular-nums', props.open ? 'text-secondary' : 'text-tertiary']">{{
            props.item.id
          }}</span>
          <span class="truncate font-medium text-text">{{ props.item.title }}</span>
          <span
            v-if="props.item.tasks || props.item.pullsWaiting"
            :class="['work-tasks shrink-0 text-12', props.open ? 'text-secondary' : 'text-tertiary']"
            >{{ props.item.tasks ? tasksText(props.item.tasks) : pullsText(props.item.pullsWaiting) }}</span
          >
        </span>
        <StagePill :stage="props.item.stage" :state="props.item.state" />
        <span class="flex min-w-0 items-center gap-2">
          <WhoMark :name="props.item.assignee" :you="props.has.you" :works="props.has.works" />
          <span :class="['truncate', props.has.you && 'font-medium text-text']">{{ props.has.name }}</span>
        </span>
        <span
          :class="[
            'text-right whitespace-nowrap tabular-nums',
            firm ? 'font-medium text-text' : props.open ? 'text-secondary' : 'text-tertiary',
          ]"
          >{{ since === null ? '' : howLong(since, store.now) }}</span
        >
      </a>
    </WTooltip>
  </li>
</template>

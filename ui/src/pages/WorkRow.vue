<script setup lang="ts">
// A row of the DevOps page: what the item is, where it stands, who has it and for how long it has been so. The whole row
// is a button (`open`), and its tooltip says what the columns cut short.
import type { WorkItem } from '../api';
import KindMark from '../components/KindMark.vue';
import StagePill from '../components/StagePill.vue';
import WhoMark from '../components/WhoMark.vue';
import WTooltip from '../components/WTooltip.vue';
import { store } from '../store';
import { howLong, isLong, tasksText, whole, whoName } from '../work';

const props = defineProps<{ item: WorkItem }>();
const emit = defineEmits<{ open: [] }>();
</script>

<template>
  <li>
    <WTooltip :text="whole(props.item, store.now, !!store.state?.desktop)" as-child>
      <button
        type="button"
        class="relative grid min-h-11 w-full cursor-pointer grid-cols-work items-center gap-x-4 px-4 text-left text-13 text-secondary hov:bg-row-hover press:bg-row-press focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-indicator"
        :data-item="props.item.id"
        @click="emit('open')"
      >
        <span class="flex min-w-0 items-center gap-2.5">
          <KindMark :kind="props.item.kind" :name="props.item.typeName" />
          <span class="shrink-0 text-tertiary tabular-nums">{{ props.item.id }}</span>
          <span class="truncate font-medium text-text">{{ props.item.title }}</span>
          <span v-if="props.item.tasks" class="work-tasks shrink-0 text-12 text-tertiary">{{
            tasksText(props.item.tasks)
          }}</span>
        </span>
        <StagePill :stage="props.item.stage" :state="props.item.state" />
        <span class="flex min-w-0 items-center gap-2">
          <WhoMark :name="props.item.assignee" :you="props.item.mine" />
          <span :class="['work-who truncate', props.item.mine && 'font-medium text-text']">{{
            whoName(props.item)
          }}</span>
        </span>
        <span
          :class="[
            'text-right whitespace-nowrap tabular-nums',
            props.item.since !== null && isLong(props.item.since, store.now)
              ? 'font-medium text-text'
              : 'text-tertiary',
          ]"
          >{{ props.item.since === null ? '' : howLong(props.item.since, store.now) }}</span
        >
      </button>
    </WTooltip>
  </li>
</template>

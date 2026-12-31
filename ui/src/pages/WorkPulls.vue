<script setup lang="ts">
// The open work item's pull requests by the change they carry: its name once, then a line for each branch it goes into,
// merged ones too, on its way from a test environment to production. Each opens in DevOps (desktop app only).
import { computed } from 'vue';
import type { WorkPull } from '../api';
import PullMark from '../components/PullMark.vue';
import WTooltip from '../components/WTooltip.vue';
import { store } from '../store';
import { pullCard } from '../tips';
import { changesOf, howLong, PULL_STATE, pullTip } from '../work';

const props = defineProps<{ pulls: WorkPull[]; opens: boolean }>();
const emit = defineEmits<{ open: [id: number] }>();
const changes = computed(() => changesOf(props.pulls));
const TONE = { draft: 'text-secondary', open: 'text-state-open', merged: 'text-state-done' };
</script>

<template>
  <ul class="-mx-2 grid grid-cols-work-pulls gap-y-3.5">
    <li v-for="c in changes" :key="c.pulls[0]!.id" class="col-span-full grid grid-cols-subgrid" data-change>
      <p class="col-span-full px-2 pb-0.5 text-pretty wrap-anywhere">{{ c.name }}</p>
      <ul class="col-span-full grid grid-cols-subgrid">
        <li v-for="p in c.pulls" :key="p.id" class="col-span-full grid grid-cols-subgrid">
          <WTooltip
            :text="pullTip(p, store.now) + (props.opens ? '\nOpens in Azure DevOps' : '')"
            :card="() => pullCard(p, store.now, props.opens)"
            :disabled="!props.opens"
            as-child
          >
            <component
              :is="props.opens ? 'button' : 'div'"
              :type="props.opens ? 'button' : undefined"
              :class="[
                'group col-span-full grid min-h-7 grid-cols-subgrid items-center rounded-lg px-2 text-left',
                props.opens &&
                  'cursor-pointer hov:bg-row-hover press:bg-row-press focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-indicator',
              ]"
              :data-pull="p.id"
              @click="props.opens && emit('open', p.id)"
            >
              <PullMark :state="p.state" />
              <span class="truncate pr-3 text-secondary">{{ p.target }}</span>
              <span :class="['font-medium whitespace-nowrap', TONE[PULL_STATE[p.state].tone]]">{{
                PULL_STATE[p.state].name
              }}</span>
              <span
                class="pl-2 text-right text-12 whitespace-nowrap text-tertiary tabular-nums group-press:text-secondary"
                >{{ p.at === null ? '' : howLong(p.at, store.now) }}</span
              >
            </component>
          </WTooltip>
        </li>
      </ul>
    </li>
  </ul>
</template>

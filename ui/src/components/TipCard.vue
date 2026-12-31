<script setup lang="ts">
// A tooltip's card: what it says as a few parts to scan (`tips.ts`), in place of a block of text. It asks what to say
// each time it opens, since that depends on what the screen cuts short then, and draws nothing when all is in sight.
import { ExternalLink } from '@lucide/vue';
import { computed } from 'vue';
import type { Tip } from '../tips';
import KindMark from './KindMark.vue';
import ProviderTile from './ProviderTile.vue';
import PullMark from './PullMark.vue';
import StageDot from './StageDot.vue';
import StateIcon from './StateIcon.vue';
import WTag from './WTag.vue';
import WhoMark from './WhoMark.vue';

const props = defineProps<{ says: () => Tip | null }>();
const tip = computed(() => props.says());
const TONE = { attn: 'font-medium text-attn', ok: 'font-medium text-ok', danger: 'font-medium text-danger' };
const LEVEL = { low: 'bg-bar-low', mid: 'bg-bar-mid', high: 'bg-bar-high', idle: 'bg-bar-idle' };
</script>

<template>
  <div
    v-if="tip"
    class="flex w-max max-w-80 flex-col gap-2 rounded-xl bg-tip-card p-3 text-12 wrap-anywhere text-text shadow-tip-card"
    data-tip-card
  >
    <div v-if="tip.over || tip.title" class="flex flex-col gap-1">
      <p v-if="tip.over" class="flex items-center gap-1.5 text-secondary">
        <KindMark v-if="tip.over.kind" :kind="tip.over.kind" />
        <PullMark v-if="tip.over.pull" :state="tip.over.pull" />
        <span class="whitespace-nowrap tabular-nums">{{ tip.over.text }}</span>
        <span v-if="tip.over.stage" class="ml-auto flex min-w-0 items-center gap-1.5 pl-3">
          <StageDot :stage="tip.over.stage.stage" /><span class="truncate">{{ tip.over.stage.state }}</span>
        </span>
      </p>
      <p v-if="tip.title" class="flex items-baseline justify-between gap-6">
        <span class="min-w-0 text-13 font-semibold text-pretty">{{ tip.title }}</span>
        <span v-if="tip.beside" class="shrink-0 text-tertiary">{{ tip.beside }}</span>
      </p>
    </div>

    <p v-if="tip.now" class="grid grid-cols-tip-now items-center gap-x-2">
      <StateIcon :state="tip.now.state" size="sm" />
      <span :class="['font-medium', tip.now.state === 'waiting' && 'text-attn']">{{ tip.now.text }}</span>
      <span class="col-start-2 text-secondary">{{ tip.now.since }}</span>
    </p>

    <p v-if="tip.text" class="text-pretty text-secondary">{{ tip.text }}</p>

    <div v-if="tip.bar" class="flex w-64 max-w-full flex-col gap-1.5">
      <span aria-hidden="true" class="relative flex h-3 items-center">
        <span class="flex h-2 w-full overflow-hidden rounded-full bg-tip-track">
          <span
            :class="['h-full shrink-0 rounded-full', LEVEL[tip.bar.level]]"
            :style="{ width: `${tip.bar.used}%` }"
          ></span>
          <span
            v-if="tip.bar.pace !== undefined"
            :class="[
              'absolute h-2 rounded-r-full border-l-2 border-tip-track bg-clip-padding opacity-35',
              LEVEL[tip.bar.level],
            ]"
            :style="{ left: `${tip.bar.used}%`, width: `${Math.max(0, tip.bar.pace - tip.bar.used)}%` }"
          ></span>
          <span
            v-if="tip.bar.mark !== undefined"
            class="tip-kept ml-auto h-full"
            :style="{ width: `${100 - Math.max(tip.bar.mark, tip.bar.used)}%` }"
          ></span>
        </span>
        <span
          v-if="tip.bar.mark !== undefined"
          class="absolute h-3.5 w-0.5 -translate-x-1/2 rounded-full bg-bar-mark"
          :style="{ left: `${tip.bar.mark}%` }"
        ></span>
      </span>
      <span class="flex justify-between gap-4 font-medium tabular-nums">
        <span>{{ tip.bar.ends[0] }}</span>
        <span>{{ tip.bar.ends[1] }}</span>
      </span>
    </div>

    <div v-if="tip.weeks?.length" class="flex w-64 max-w-full flex-col gap-1.5">
      <span class="text-tertiary">Earlier weeks</span>
      <span class="grid grid-cols-6 gap-2">
        <span v-for="(week, k) in tip.weeks" :key="k" class="flex flex-col items-center gap-1" data-week>
          <span aria-hidden="true" class="flex h-9 w-full items-end">
            <span class="min-h-0.5 w-full rounded-t-xs bg-control" :style="{ height: `${week}%` }"></span>
          </span>
          <span class="text-tertiary tabular-nums">{{ week }}%</span>
        </span>
      </span>
    </div>

    <div v-if="tip.order" class="grid grid-cols-tip-order items-center gap-x-5 gap-y-1.5">
      <span class="text-tertiary">Order</span>
      <span class="text-right text-tertiary">Week resets</span>
      <template v-for="(l, k) in tip.order" :key="k">
        <span class="flex min-w-0 items-center gap-2">
          <ProviderTile :provider="l.provider" size="sm" />
          <span :class="['min-w-0', l.strong && 'font-semibold']">{{ l.name }}</span>
          <WTag v-if="l.tag" :look="l.attn ? 'attn' : 'quiet'">{{ l.tag }}</WTag>
        </span>
        <span
          :class="[
            'text-right whitespace-nowrap tabular-nums',
            l.attn ? 'font-medium text-attn' : l.strong ? 'font-medium' : 'text-secondary',
          ]"
          >{{ l.value }}</span
        >
      </template>
    </div>

    <dl v-if="tip.rows?.length" class="grid grid-cols-tip-rows items-start gap-x-4 gap-y-1.5">
      <template v-for="(r, k) in tip.rows" :key="k">
        <dt class="text-tertiary">{{ r.label }}</dt>
        <dd class="flex min-w-0 items-start gap-1.5">
          <!-- What draws the value stands on its first line. -->
          <span v-if="r.stage || r.kind || r.state || r.provider || r.who" class="flex h-4.5 shrink-0 items-center">
            <StageDot v-if="r.stage" :stage="r.stage" />
            <KindMark v-else-if="r.kind" :kind="r.kind" />
            <StateIcon v-else-if="r.state" :state="r.state" size="sm" />
            <ProviderTile v-else-if="r.provider" :provider="r.provider" size="sm" />
            <WhoMark v-else-if="r.who" :name="r.who.name" :you="r.who.you" />
          </span>
          <span :class="['min-w-0 text-pretty', r.tone && !r.sub && TONE[r.tone]]">{{ r.value }}</span>
          <span v-if="r.sub" :class="['shrink-0', r.tone ? TONE[r.tone] : 'text-tertiary']">{{ r.sub }}</span>
        </dd>
      </template>
    </dl>

    <p v-if="tip.foot || tip.opens" class="flex items-center gap-1.5 border-t border-divider pt-2 text-tertiary">
      <ExternalLink v-if="tip.opens" class="size-3 shrink-0" aria-hidden="true" />{{
        tip.foot ?? 'Opens in Azure DevOps'
      }}
    </p>
  </div>
</template>

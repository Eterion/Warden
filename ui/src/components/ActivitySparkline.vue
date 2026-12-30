<script setup lang="ts">
// The last 2 hours as a small area chart in the current text colour (the account's): a step line of how many sessions
// were working every 5 minutes, a light wash under it, and amber dots where a session started waiting for you. It
// stretches to its box; its lines keep their width and its dots stay round. The words are in its tooltip, from the
// keyboard too; a mouse click is left to the row it stands in. No chart library.
import { computed } from 'vue';
import { SPARK, sparkPaths, type Point } from '../sessions';
import { sparkTip } from '../tips';
import WTooltip from './WTooltip.vue';

const props = defineProps<{ points: Point[]; most: number; name: string }>();
const paths = computed(() => sparkPaths(props.points, props.most, props.name));
</script>

<template>
  <WTooltip :text="paths.label" :card="() => sparkTip(props.points)" as-child>
    <button
      type="button"
      :aria-label="paths.label"
      class="block w-full cursor-pointer rounded-sm focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-indicator"
      data-last-hours
      @click="$event.detail === 0 && $event.stopPropagation()"
    >
      <svg
        :viewBox="`0 0 ${SPARK.width} ${SPARK.height}`"
        preserveAspectRatio="none"
        aria-hidden="true"
        class="block h-9 w-full overflow-visible"
      >
        <path :d="paths.area" class="fill-current stroke-none" fill-opacity="0.12" />
        <path
          :d="paths.line"
          class="fill-none stroke-current"
          stroke-width="1.5"
          stroke-linejoin="round"
          vector-effect="non-scaling-stroke"
        />
        <!-- Dots as round line ends, so stretching the chart does not flatten them: the card's colour, then amber. -->
        <g v-for="(d, i) in paths.dots" :key="i" data-waited>
          <path
            :d="`M${d.x} ${d.y}h0`"
            class="stroke-panel"
            stroke-width="9"
            stroke-linecap="round"
            vector-effect="non-scaling-stroke"
          />
          <path
            :d="`M${d.x} ${d.y}h0`"
            class="stroke-attn-icon"
            stroke-width="6"
            stroke-linecap="round"
            vector-effect="non-scaling-stroke"
          />
        </g>
      </svg>
    </button>
  </WTooltip>
</template>

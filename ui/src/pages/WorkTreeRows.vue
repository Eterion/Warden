<script setup lang="ts">
// The rows of the DevOps page's trees, for a list around them: an item's own, and under it what it has in the other
// lists, with a link there. Only items that stand beside each other have a divider between them.
import WorkTreeLines from '../components/WorkTreeLines.vue';
import type { WorkItem } from '../api';
import { workPath, type WorkTab } from '../route';
import { openLines, type WorkLine } from '../tree';
import type { Holder } from '../work';
import WorkRow from './WorkRow.vue';

const props = defineProps<{
  lines: WorkLine[];
  tab: WorkTab;
  opened: number | null;
  has: (i: WorkItem) => Holder;
  parentOf: (i: WorkItem) => WorkItem | null;
  folded: (l: WorkLine) => boolean;
}>();
const emit = defineEmits<{ fold: [id: number] }>();
</script>

<template>
  <template
    v-for="(l, n) in openLines(props.lines, props.folded)"
    :key="l.elsewhere ? `elsewhere:${l.item.id}` : l.item.id"
  >
    <li
      v-if="l.elsewhere"
      class="work-tree flex h-8 items-center pl-2 text-12 text-tertiary"
      :data-elsewhere="l.item.id"
    >
      <WorkTreeLines :depth="l.depth" :rails="l.rails" last long />
      <span class="ml-7 flex gap-3">
        <a
          v-for="e in l.elsewhere"
          :key="e.text"
          :href="`#/${workPath(e.tab, e.item)}`"
          :aria-label="`${e.text}, under ${l.item.title}`"
          class="rounded-sm py-1 underline-offset-2 hov:text-text hov:underline press:text-text focus-visible:outline-2 focus-visible:outline-indicator"
          >{{ e.text }}</a
        >
      </span>
    </li>
    <WorkRow
      v-else
      :class="n && !l.depth && 'border-t border-divider'"
      :item="l.item"
      :line="l"
      :has="props.has(l.item)"
      :parent="props.parentOf(l.item)"
      :href="`#/${workPath(props.tab, l.item.id)}`"
      :open="l.item.id === props.opened"
      :folded="props.folded(l)"
      @fold="emit('fold', l.item.id)"
    />
  </template>
</template>

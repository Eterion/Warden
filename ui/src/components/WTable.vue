<script setup lang="ts">
// A table (ARIA roles on a grid, so columns line up without <table>): a line of quiet column heads over a hairline, then
// the rows (WTableRow) with faint dividers, on a card of its own. `cols` is the grid template and gap, shared by the
// header and every row through provide. With `bare` a widget supplies the card. On a page the table scrolls sideways and
// the caller's classes (a minimum width) go on the table inside.
// Name the table with aria-label or aria-labelledby.
import { provide } from 'vue';
import { TABLE_COLS } from './table';

defineOptions({ inheritAttrs: false });
const props = withDefaults(defineProps<{ cols: string; on?: 'modal' | 'panel'; bare?: boolean }>(), { on: 'modal' });
provide(TABLE_COLS, () => props.cols);

const HEAD = 'grid items-center border-b border-divider px-4 pt-2.5 pb-2 text-12 text-tertiary';
</script>

<template>
  <div v-if="props.on === 'panel'" class="overflow-x-auto rounded-b-xl" :class="!props.bare && 'card'">
    <div role="table" v-bind="$attrs">
      <div role="rowgroup">
        <div role="row" :class="[HEAD, props.cols]"><slot name="head" /></div>
      </div>
      <div role="rowgroup"><slot /></div>
    </div>
  </div>
  <div v-else role="table" v-bind="$attrs" :class="!props.bare && 'card'">
    <div role="rowgroup">
      <div role="row" :class="[HEAD, props.cols]">
        <slot name="head" />
      </div>
    </div>
    <div role="rowgroup"><slot /></div>
  </div>
</template>

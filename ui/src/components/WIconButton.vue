<script setup lang="ts">
// A button that is only an icon, named by its label. Use md beside a heading, sm in compact page controls and the top
// strip, row (a step smaller) on a table row, xs for a bare icon beside a small heading (the sidebar's Accounts),
// which only changes its icon's colour on hover and press, and nav for a square at a NavItem's height and icon size
// (the theme button beside Settings). `danger` turns the icon red on hover, for what removes something. `tip` says
// what it does in the shared tooltip, on `side`, with its shortcut (`keys`).
//
// One that cannot be used now says why (`disabledReason`): it stays focusable with `aria-disabled`, shows the reason in
// the shared tooltip on hover and focus, does nothing when activated, and has no hover or pressed state; only its icon
// fades. A button that is usable only sometimes passes `null` while it is: it stays the same element either way, so
// focus stays on it as it changes (Next turning off on arriving at today).
import { computed, useAttrs, type Component } from 'vue';
import WTooltip from './WTooltip.vue';

defineOptions({ inheritAttrs: false });
const props = withDefaults(
  defineProps<{
    label: string;
    icon: Component;
    size?: 'md' | 'sm' | 'row' | 'xs' | 'nav';
    disabledReason?: string | null;
    danger?: boolean;
    tip?: string;
    keys?: string;
    side?: 'top' | 'right';
  }>(),
  { size: 'md', disabledReason: undefined, danger: false, tip: undefined, keys: undefined, side: 'top' },
);

/** What it passes on: everything but its click handler while it cannot be used, so activating it does nothing. */
const attrs = useAttrs();
const off = computed(() => !!props.disabledReason);
const passed = computed(() =>
  off.value ? Object.fromEntries(Object.entries(attrs).filter(([k]) => k !== 'onClick')) : attrs,
);

const BASE =
  'inline-flex shrink-0 cursor-pointer items-center justify-center text-icon focus-visible:outline-2 focus-visible:outline-indicator';
const SHAPE = {
  md: 'size-8 rounded-lg',
  sm: 'size-8 rounded-lg',
  row: 'size-7 rounded-lg',
  xs: 'size-6 rounded-md',
  nav: 'size-9 rounded-lg',
};
const FILLS = 'hov:bg-chip-off press:bg-press';
const LOOK = {
  md: FILLS,
  sm: FILLS,
  row: `${FILLS} hov:text-icon-hover press:text-text`,
  xs: 'hov:text-icon-hover press:text-text',
  nav: FILLS,
};
const DANGER = 'hov:bg-chip-off press:bg-press hov:text-danger press:text-danger focus-visible:text-danger';
const ICON = { md: 'size-4.5', sm: 'size-4', row: 'size-3.75', xs: 'size-3.5', nav: 'size-4.5' };
const look = computed(() => (props.danger ? DANGER : LOOK[props.size]));
</script>

<template>
  <WTooltip
    v-if="props.disabledReason !== undefined || props.tip !== undefined"
    :text="props.disabledReason || props.tip || ''"
    :keys="off ? undefined : props.keys"
    :disabled="!off && !props.tip"
    :side="props.side"
    as-child
  >
    <button
      v-bind="passed"
      type="button"
      :aria-label="props.label"
      :aria-disabled="off ? 'true' : undefined"
      :class="[BASE, SHAPE[props.size], off ? 'cursor-not-allowed' : look]"
    >
      <component :is="props.icon" :class="[ICON[props.size], off && 'opacity-40']" aria-hidden="true" />
    </button>
  </WTooltip>
  <button v-else v-bind="$attrs" type="button" :aria-label="props.label" :class="[BASE, SHAPE[props.size], look]">
    <component :is="props.icon" :class="ICON[props.size]" aria-hidden="true" />
  </button>
</template>

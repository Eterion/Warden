<script setup lang="ts">
// A chip that is on or off (aria-pressed). On is a grey fill, off an outline. `filled` is for a set of options that
// each count; `outline` is a quieter pick from a list, its text cut short to fit; `filter` is a small one in a card's
// header (Limit resets), with a `mark` before its text that is grey while it is off.
const props = withDefaults(defineProps<{ pressed: boolean; look?: 'filled' | 'outline' | 'filter' }>(), {
  look: 'filled',
});

const BASE =
  'group inline-flex max-w-full cursor-pointer items-center font-medium text-secondary inset-ring-1 inset-ring-outline-border hov:bg-chip-off press:bg-press focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-indicator aria-pressed:bg-press aria-pressed:text-text aria-pressed:inset-ring-0 aria-pressed:hov:bg-press-strong aria-pressed:press:bg-press-strong';
const LOOK = {
  filled: 'h-8 gap-1.5 rounded-lg px-3 text-13',
  outline: 'h-7 rounded-lg px-2.5 text-12',
  filter: 'h-7 gap-1.5 rounded-lg px-2 text-12',
};
</script>

<template>
  <button type="button" :aria-pressed="props.pressed" :class="[BASE, LOOK[props.look]]">
    <slot name="mark" />
    <span class="truncate"><slot /></span>
    <slot name="end" />
  </button>
</template>

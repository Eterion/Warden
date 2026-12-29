<script setup lang="ts">
// A small tag beside a name: grey ("Not used", "New", "Claude app", a count), outlined for the account that is next in
// line for work, a pull request's state, blue while open and green once merged, or amber for how many need the user.
const LOOK = {
  quiet: 'bg-chip-off text-chip-off-text',
  accent: 'text-secondary inset-ring-1 inset-ring-outline-border',
  open: 'bg-state-open-soft text-state-open',
  done: 'bg-state-done-soft text-state-done',
  attn: 'bg-attn-soft text-attn',
};
const props = withDefaults(defineProps<{ look?: keyof typeof LOOK }>(), { look: 'quiet' });
</script>

<template>
  <span
    :class="[
      'inline-flex h-5 shrink-0 items-center rounded-md px-1.5 text-11 font-medium whitespace-nowrap',
      LOOK[props.look],
    ]"
  >
    <slot />
  </span>
</template>

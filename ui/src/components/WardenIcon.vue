<script setup lang="ts">
// Warden's line icon, used where Warden itself is meant (the Memory page's "Warden itself"): the app icon's gate
// (crates/warden-desktop/icons/warden.svg) as two lines, the arch and the slanted door in it. Drawn as a Lucide icon is,
// on the same 24 grid: no fill, round caps and joins, in currentColor.
const props = withDefaults(defineProps<{ size?: number | string; strokeWidth?: number | string }>(), {
  size: 24,
  strokeWidth: 2,
});
</script>

<template>
  <svg
    :width="props.size"
    :height="props.size"
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    :stroke-width="props.strokeWidth"
    stroke-linecap="round"
    stroke-linejoin="round"
    data-warden-icon
  >
    <path d="M3 21v-9a9 9 0 0 1 18 0v9" />
    <path d="M8.5 21v-9a3.5 3.5 0 0 1 7 0v5Z" />
  </svg>
</template>

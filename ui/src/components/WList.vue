<script setup lang="ts">
// A plain list with faint dividers between rows, on a card of its own; a widget supplies the card for a bare list.
const props = defineProps<{ bare?: boolean }>();
</script>

<template>
  <ul class="overflow-hidden rounded-b-xl" :class="!props.bare && 'card'">
    <slot />
  </ul>
</template>

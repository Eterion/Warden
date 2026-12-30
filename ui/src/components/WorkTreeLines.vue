<script setup lang="ts">
// The thin lines of the DevOps page's trees, from the middle of a parent's fold button to the row under it, as deep as
// it goes. How wide a level is depends on the list's own width (work-tree in tokens.css). Decoration: the row says
// what it is under.
const props = defineProps<{
  depth: number;
  rails: boolean[];
  last: boolean;
  /** The row has no fold button, so its line reaches on to its mark. */
  long: boolean;
}>();
</script>

<template>
  <span v-for="level in props.depth" :key="level" aria-hidden="true" class="work-level relative shrink-0 self-stretch">
    <span
      v-if="level < props.depth ? props.rails[level - 1] : !props.last"
      class="absolute -top-px bottom-0 left-3 border-l border-divider-strong"
    ></span>
    <span
      v-if="level === props.depth"
      :class="[
        'absolute -top-px bottom-1/2 left-3 border-b border-divider-strong',
        props.last && 'rounded-bl-md border-l',
        props.long ? 'work-branch-long' : 'work-branch',
      ]"
    ></span>
  </span>
</template>

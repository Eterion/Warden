<script setup lang="ts">
// A part of the open work item: its name, what counts in it, and what it holds. A line stands over it, but not in the
// grey column at the side, where room alone sets the parts apart.
const props = defineProps<{ id: string; title: string; note?: string; side?: boolean }>();
</script>

<template>
  <section
    :aria-labelledby="`${props.id}-heading`"
    :class="['text-13', props.side ? 'work-section-side' : 'work-section']"
  >
    <div class="mb-2.5 flex items-baseline gap-2.5">
      <h3 :id="`${props.id}-heading`" class="text-16 font-semibold">{{ props.title }}</h3>
      <span v-if="props.note" class="text-tertiary tabular-nums" data-note>{{ props.note }}</span>
    </div>
    <slot />
  </section>
</template>

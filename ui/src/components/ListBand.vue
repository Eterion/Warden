<script setup lang="ts">
// A group in a list card: a line with its mark, name and count that folds the rows under it. Its chevron shows under
// the pointer, with focus and while it is folded. `undivided`: the rows draw their own dividers.
import { ChevronDown, ChevronRight } from '@lucide/vue';

const folded = defineModel<boolean>('folded', { required: true });
const props = defineProps<{ name: string; count: number; undivided?: boolean }>();
</script>

<template>
  <section class="border-t border-divider first:border-t-0">
    <h3>
      <button
        type="button"
        :aria-expanded="!folded"
        class="group flex h-9 w-full cursor-pointer items-center gap-2.5 bg-row-hover px-4 text-left text-13 hov:bg-row-press press:bg-press focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-indicator"
        data-band
        @click="folded = !folded"
      >
        <span v-if="$slots.mark" class="inline-flex w-4 shrink-0 justify-center"><slot name="mark" /></span>
        <span class="font-semibold">{{ props.name }}</span>
        <span class="text-tertiary tabular-nums">{{ props.count }}</span>
        <component
          :is="folded ? ChevronRight : ChevronDown"
          :class="[
            'size-3.5 shrink-0 text-icon',
            !folded && 'opacity-0 group-hov:opacity-100 group-focus-visible:opacity-100',
          ]"
          aria-hidden="true"
        />
      </button>
    </h3>
    <ul v-if="!folded" :class="['border-t border-divider', !props.undivided && 'divide-y divide-divider']">
      <slot />
    </ul>
  </section>
</template>

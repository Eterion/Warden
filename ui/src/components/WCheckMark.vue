<script setup lang="ts">
// A checkbox's box, drawn the same everywhere: filled in the text colour with a check when on (a dash when partly),
// an outline when off. The control around it is the caller's; it lights with the `group` it sits in.
import { Check, Minus } from '@lucide/vue';

const props = defineProps<{ checked: boolean | 'mixed' }>();
</script>

<template>
  <span
    aria-hidden="true"
    :class="[
      'inline-flex size-4 shrink-0 items-center justify-center rounded-check',
      props.checked
        ? 'bg-text text-panel group-hov:bg-secondary group-press:bg-secondary'
        : 'border border-control bg-panel group-hov:border-control-press group-press:bg-press',
    ]"
  >
    <Check v-if="props.checked === true" class="size-3" :stroke-width="3" />
    <Minus v-else-if="props.checked === 'mixed'" class="size-3" :stroke-width="3" />
  </span>
</template>

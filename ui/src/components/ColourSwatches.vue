<script setup lang="ts" generic="T extends string">
// Colours to pick one from, as a radio group: round swatches, each named in the shared tooltip and to screen readers.
// The chosen one has a check and a ring in its own colour, a gap apart. `swatch` is the class that gives the colour
// as text.
import { Check } from '@lucide/vue';
import { RadioGroupItem, RadioGroupRoot } from 'reka-ui';
import WTooltip from './WTooltip.vue';

const model = defineModel<T>({ required: true });
const props = defineProps<{
  label: string;
  options: { value: T; label: string; swatch: string }[];
}>();
</script>

<template>
  <RadioGroupRoot
    v-model="model"
    :aria-label="props.label"
    orientation="horizontal"
    class="flex flex-wrap items-center gap-3"
  >
    <!-- The tooltip's trigger sets a data-state of its own, so what is chosen is read from the model. -->
    <WTooltip v-for="o in props.options" :key="o.value" :text="o.label" as-child>
      <RadioGroupItem
        :value="o.value"
        :aria-label="o.label"
        :data-swatch="o.value"
        :class="[
          'group relative inline-flex size-7 cursor-pointer items-center justify-center rounded-full bg-current focus-visible:outline-2 focus-visible:outline-offset-5 focus-visible:outline-indicator',
          o.swatch,
        ]"
      >
        <span
          v-if="model === o.value"
          aria-hidden="true"
          class="absolute -inset-1 rounded-full border-2 border-current"
        ></span>
        <span
          v-else
          aria-hidden="true"
          class="absolute -inset-1 rounded-full border-2 border-transparent group-hov:border-outline-border group-press:border-control"
        ></span>
        <Check v-if="model === o.value" class="size-4 text-on-swatch" :stroke-width="3" aria-hidden="true" />
      </RadioGroupItem>
    </WTooltip>
  </RadioGroupRoot>
</template>

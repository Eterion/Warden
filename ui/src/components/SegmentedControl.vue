<script setup lang="ts" generic="T extends string">
// A segmented control: one choice from a few, as a radio group. A white thumb sits under the chosen one and slides to
// the next; it is measured from the chosen button, so options of any width fit.
import { useResizeObserver } from '@vueuse/core';
import { RadioGroupItem, RadioGroupRoot } from 'reka-ui';
import { nextTick, onMounted, ref, useTemplateRef, watch, type Component } from 'vue';

const model = defineModel<T>({ required: true });
const props = defineProps<{
  label: string;
  options: { value: T; label: string; icon?: Component }[];
  full?: boolean;
}>();

const root = useTemplateRef<{ $el: HTMLElement }>('root');
const thumb = ref<{ x: number; width: number } | null>(null);
/** Slides only once it has been placed, so it does not glide in as the control appears. */
const placed = ref(false);

function measure(): void {
  const at = props.options.findIndex((o) => o.value === model.value);
  const chosen = root.value?.$el.querySelectorAll<HTMLElement>('[role=radio]')[at];
  thumb.value = chosen?.offsetWidth ? { x: chosen.offsetLeft, width: chosen.offsetWidth } : null;
}
onMounted(() => {
  measure();
  void nextTick(() => requestAnimationFrame(() => (placed.value = true)));
});
watch(model, measure, { flush: 'post' });
useResizeObserver(() => root.value?.$el, measure);
</script>

<template>
  <RadioGroupRoot
    ref="root"
    v-model="model"
    :aria-label="props.label"
    orientation="horizontal"
    :class="['relative rounded-lg bg-seg-track p-0.5', props.full ? 'grid grid-cols-2' : 'inline-flex']"
  >
    <span
      v-if="thumb"
      aria-hidden="true"
      :class="['absolute top-0.5 bottom-0.5 left-0 rounded-md bg-seg-sel shadow-seg', placed && 'slides']"
      :style="{ translate: `${thumb.x}px`, width: `${thumb.width}px` }"
    ></span>
    <RadioGroupItem
      v-for="o in props.options"
      :key="o.value"
      :value="o.value"
      class="relative inline-flex h-7 cursor-pointer items-center justify-center gap-1.5 rounded-md px-3 text-13 font-medium whitespace-nowrap text-secondary hov:text-text press:text-text focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-indicator data-[state=checked]:text-text"
    >
      <component :is="o.icon" v-if="o.icon" class="size-3.5" aria-hidden="true" />
      {{ o.label }}
    </RadioGroupItem>
  </RadioGroupRoot>
</template>

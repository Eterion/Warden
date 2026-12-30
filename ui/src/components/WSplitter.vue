<script setup lang="ts">
// The line between two panes that drags to share their width (the ARIA window splitter): a short grip in the gap, longer
// under the pointer and with focus, and in the accent while it is dragged. Arrows move it, Home and End go to its ends,
// and a double-click or Enter puts it back.
import { ref, useTemplateRef } from 'vue';
import WTooltip from './WTooltip.vue';

/** `bounds`: the first pane's width in pixels now, and how far it can go. */
const props = defineProps<{
  label: string;
  controls: string;
  bounds: () => { now: number; min: number; max: number };
}>();
const emit = defineEmits<{ move: [width: number]; reset: [] }>();
const STEP = 24;

const line = useTemplateRef<HTMLElement>('line');
const drag = ref<{ x: number; width: number } | null>(null);
/** Where it stands between its ends, 0 to 100, as screen readers hear it. */
const at = ref(0);
function say(): void {
  const { now, min, max } = props.bounds();
  at.value = Math.min(100, Math.max(0, Math.round(((now - min) / Math.max(1, max - min)) * 100)));
}

function start(e: PointerEvent): void {
  if (e.button !== 0) return;
  // Nothing on the page gets selected while it is dragged.
  e.preventDefault();
  line.value?.focus({ preventScroll: true });
  line.value?.setPointerCapture(e.pointerId);
  drag.value = { x: e.clientX, width: props.bounds().now };
}
function move(width: number): void {
  const { min, max } = props.bounds();
  emit('move', Math.min(max, Math.max(min, width)));
  requestAnimationFrame(say);
}
function key(e: KeyboardEvent): void {
  if (e.ctrlKey || e.altKey || e.metaKey) return;
  if (e.key === 'Enter') {
    e.preventDefault();
    return reset();
  }
  const { now, min, max } = props.bounds();
  const to = { ArrowLeft: now - STEP, ArrowRight: now + STEP, Home: min, End: max }[e.key];
  if (to === undefined) return;
  e.preventDefault();
  move(to);
}
function reset(): void {
  emit('reset');
  requestAnimationFrame(say);
}
</script>

<template>
  <WTooltip text="Drag to resize. Double-click or press Enter to put it back" :disabled="!!drag" as-child>
    <div
      ref="line"
      role="separator"
      tabindex="0"
      aria-orientation="vertical"
      :aria-label="props.label"
      :aria-controls="props.controls"
      :aria-valuenow="at"
      class="group work-splitter relative flex w-4 shrink-0 cursor-col-resize touch-none items-center justify-center outline-none"
      data-splitter
      @focus="say"
      @pointerdown="start"
      @pointermove="drag && move(drag.width + $event.clientX - drag.x)"
      @lostpointercapture="drag = null"
      @dblclick="reset"
      @keydown="key"
    >
      <span
        :class="[
          'w-1 rounded-full',
          drag
            ? 'h-20 bg-indicator'
            : 'h-8 bg-divider-strong group-hov:h-14 group-hov:bg-icon group-focus-visible:h-14 group-focus-visible:bg-indicator',
        ]"
      ></span>
    </div>
  </WTooltip>
</template>

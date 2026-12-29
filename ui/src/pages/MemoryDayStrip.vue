<script setup lang="ts">
// The Memory page's days: a strip of the last days that fit (up to 30), each a small button with its weekday's letter
// over its number, then Previous and Next (the nearest days with recordings) and Today. The day shown is filled, today
// has a short line under its number, and a day without recordings is faint and says why in its tooltip. When the day
// shown is older than the strip reaches, the strip moves to put it in the middle.
// The days are one tab stop: arrow keys move between them, Home and End go to the ends, Enter picks.
import { ChevronLeft, ChevronRight } from '@lucide/vue';
import { useElementSize } from '@vueuse/core';
import { computed, nextTick, ref, useTemplateRef, watch } from 'vue';
import WButton from '../components/WButton.vue';
import WIconButton from '../components/WIconButton.vue';
import WTooltip from '../components/WTooltip.vue';
import { dayTitle, daysUpTo, moveDay, stepDays } from '../memory';

const props = defineProps<{
  /** The day shown (yyyy-MM-dd). */
  day: string;
  today: string;
  /** The days with recordings (yyyy-MM-dd), as `MemoryDay` lists them. */
  recorded: string[];
  /** The list of recorded days has come. */
  ready: boolean;
}>();
const emit = defineEmits<{ pick: [day: string] }>();

const MOST = 30;
const NARROWEST = 34;

const strip = useTemplateRef<HTMLElement>('strip');
const { width } = useElementSize(strip);
/** How many days fit; all of them until the strip has been measured. */
const room = computed(() => (width.value ? Math.max(1, Math.min(MOST, Math.floor(width.value / NARROWEST))) : MOST));

const recorded = computed(() => new Set(props.recorded));
const days = computed(() => {
  const latest = daysUpTo(props.today, room.value);
  const last = latest.includes(props.day) ? props.today : moveDay(props.day, Math.floor(room.value / 2));
  return (last === props.today ? latest : daysUpTo(last, room.value)).map((iso) => {
    const can = iso <= props.today && (iso === props.today || iso === props.day || recorded.value.has(iso));
    const title = dayTitle(iso, props.today);
    return {
      iso,
      can,
      letter: title.slice(0, 1),
      number: Number(iso.slice(8)),
      title,
      tip:
        iso > props.today
          ? `${title}\nStill to come.`
          : can
            ? iso === props.today
              ? `${title}\nToday`
              : title
            : props.ready
              ? `${title}\nNothing was recorded on this day.`
              : title,
    };
  });
});
const steps = computed(() => stepDays(props.recorded, props.day, props.today));
const isToday = computed(() => props.day === props.today);

/** The day that takes the strip's tab stop: the one the arrow keys were on, else the one shown. */
const at = ref<string | null>(null);
const stop = computed(() => (days.value.some((d) => d.iso === at.value) ? at.value : props.day));
watch(
  () => props.day,
  () => (at.value = null),
);

function pick(d: { iso: string; can: boolean }): void {
  if (d.can) emit('pick', d.iso);
}

async function onKey(e: KeyboardEvent): Promise<void> {
  const list = days.value;
  const now = list.findIndex((d) => d.iso === stop.value);
  const to = { ArrowLeft: now - 1, ArrowRight: now + 1, Home: 0, End: list.length - 1 }[e.key];
  if (to === undefined) return;
  e.preventDefault();
  const next = list[Math.max(0, Math.min(list.length - 1, to))];
  if (!next) return;
  at.value = next.iso;
  await nextTick();
  strip.value?.querySelector<HTMLElement>(`[data-value="${next.iso}"]`)?.focus();
}
</script>

<template>
  <div class="card flex items-center gap-2 p-1.5" data-day-strip>
    <div ref="strip" role="group" aria-label="Days" class="flex min-w-0 flex-auto" @keydown="onKey">
      <WTooltip v-for="d in days" :key="d.iso" :text="d.tip" as-child>
        <button
          type="button"
          :data-value="d.iso"
          :aria-pressed="d.iso === props.day"
          :aria-current="d.iso === props.today ? 'date' : undefined"
          :aria-disabled="d.can ? undefined : 'true'"
          :tabindex="d.iso === stop ? 0 : -1"
          :class="[
            'relative flex h-11 min-w-0 flex-1 flex-col items-center justify-center rounded-lg focus-visible:outline-2 focus-visible:-outline-offset-1 focus-visible:outline-indicator',
            d.iso === props.day
              ? 'cursor-pointer bg-primary text-on-primary hov:bg-primary-hover press:bg-primary-press'
              : d.can
                ? 'cursor-pointer text-text hov:bg-chip-off press:bg-press'
                : 'cursor-default text-text',
          ]"
          @click="pick(d)"
        >
          <span class="sr-only">{{ d.title }}</span>
          <!-- Only what a day without recordings says is faint, never its focus ring. -->
          <span
            aria-hidden="true"
            :class="['text-10 font-medium', d.iso !== props.day && 'text-tertiary', !d.can && 'opacity-40']"
            >{{ d.letter }}</span
          >
          <span aria-hidden="true" :class="['text-13 font-semibold tabular-nums', !d.can && 'opacity-40']">{{
            d.number
          }}</span>
          <span
            v-if="d.iso === props.today"
            aria-hidden="true"
            :class="[
              'absolute bottom-0.5 h-0.5 w-3 rounded-full',
              d.iso === props.day ? 'bg-on-primary' : 'bg-primary',
            ]"
            data-today-mark
          ></span>
        </button>
      </WTooltip>
    </div>
    <div class="flex shrink-0 items-center gap-1 border-l border-divider-strong pl-2">
      <WIconButton
        label="Previous day"
        :icon="ChevronLeft"
        size="sm"
        :disabled-reason="steps.prev ? null : 'No earlier day was recorded.'"
        @click="steps.prev && emit('pick', steps.prev)"
      />
      <WIconButton
        label="Next day"
        :icon="ChevronRight"
        size="sm"
        :disabled-reason="steps.next ? null : 'This is today: there is no later day.'"
        @click="steps.next && emit('pick', steps.next)"
      />
      <WButton variant="quiet" :disabled-reason="isToday ? 'This is today.' : null" @click="emit('pick', props.today)"
        >Today</WButton
      >
    </div>
  </div>
</template>
